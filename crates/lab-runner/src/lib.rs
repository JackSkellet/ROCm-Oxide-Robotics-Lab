//! Orchestration layer for the robotics lab CLI.

use lab_project::{LabProject, ScenarioRef};
use lab_report::{
    ArtifactSummary, DatasetSummary, ReportStatus, RunReport as CommandRunReport,
    ScenarioSummary as ReportScenarioSummary,
};
use lab_scenarios::{
    ScenarioCatalog, ScenarioError, ScenarioSelection, ScenarioSummary, load_scenario,
    load_scenario_path, selection_from_scenario_ref, sim_root_from_lab_root,
};
use serde::{Deserialize, Serialize};
use sim_core::Scene;
use sim_datasets::{
    DatasetFrameMetadata, DatasetWriter, LidarFrameMetadata, ScenarioFrameMetadata, SensorImageSet,
    camera_for_dataset_frame, frame_output_paths_for_config, randomize_camera_for_frame,
    randomize_scene_for_frame, synthetic_lidar_frame,
};
use sim_sensors::{RgbCameraSensor, scene_object_ids};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RunnerError {
    #[error(transparent)]
    Scenario(#[from] ScenarioError),
    #[error("failed to read scene `{path}`: {source}")]
    ReadScene {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse scene `{path}`: {source}")]
    ParseScene {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("output directory `{0}` already exists and is not empty; pass overwrite to replace it")]
    OutputExists(PathBuf),
    #[error("failed to prepare output directory `{path}`: {source}")]
    PrepareOutput {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("dataset writer failed: {0}")]
    Dataset(#[from] sim_datasets::DatasetError),
    #[error("dataset validation failed: {0}")]
    Validation(#[from] sim_datasets::ValidationError),
    #[error("report failed: {0}")]
    Report(#[from] lab_report::ReportError),
    #[error("I/O operation failed for `{path}`: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("ROCm backend is declared for the workspace but is not wired into lab-runner yet")]
    RocmBackendNotWired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendPreference {
    CpuPreview,
    Rocm,
}

impl BackendPreference {
    pub fn label(self) -> &'static str {
        match self {
            Self::CpuPreview => "cpu-preview",
            Self::Rocm => "rocm",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRequest {
    pub scenario: ScenarioSelection,
    pub backend: BackendPreference,
    pub output_dir: Option<PathBuf>,
    pub frame_count: Option<u32>,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunReport {
    pub project_name: String,
    pub scenario_name: String,
    pub scenario_path: PathBuf,
    pub scene_path: PathBuf,
    pub backend_label: String,
    pub output_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub frame_count: u32,
    pub sensor_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerConfig {
    pub lab_root: PathBuf,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        Self {
            lab_root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectScenarioRequest {
    pub config: RunnerConfig,
    pub scenario: ScenarioRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioInspection {
    pub alias: Option<String>,
    pub name: String,
    pub path: PathBuf,
    pub scene_path: PathBuf,
    pub rig_name: String,
    pub sensor_count: usize,
    pub camera_count: usize,
    pub lidar_count: usize,
    pub frame_count: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: String,
    pub status: DoctorStatus,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorStatus {
    Ok,
    Warn,
    Error,
}

impl DoctorReport {
    pub fn has_errors(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.status == DoctorStatus::Error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetRequest {
    pub config: RunnerConfig,
    pub scenario: ScenarioRef,
    pub frames: u32,
    pub out: PathBuf,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetRun {
    pub report: RunReport,
    pub command_report: CommandRunReport,
    pub report_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderOneRequest {
    pub config: RunnerConfig,
    pub scenario: ScenarioRef,
    pub out: PathBuf,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderOneRun {
    pub command_report: CommandRunReport,
    pub report_path: PathBuf,
    pub output_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateDatasetRequest {
    pub dataset: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationRun {
    pub frame_count: u32,
    pub report: CommandRunReport,
}

pub fn list_scenarios(
    config: RunnerConfig,
) -> Result<Vec<lab_scenarios::BuiltInScenario>, RunnerError> {
    Ok(ScenarioCatalog::from_lab_root(config.lab_root)
        .built_ins()
        .to_vec())
}

pub fn inspect_scenario(
    request: InspectScenarioRequest,
) -> Result<ScenarioInspection, RunnerError> {
    let catalog = ScenarioCatalog::from_lab_root(&request.config.lab_root);
    let resolved = catalog.resolve_scenario_ref(&request.scenario)?;
    let project = project_for_runner(&request.config);
    let selector = match &resolved.alias {
        Some(alias) => ScenarioSelection::Alias(alias.clone()),
        None => ScenarioSelection::Path(resolved.path.clone()),
    };
    let loaded = load_scenario_path(&project, resolved.path, resolved.alias.clone(), selector)?;
    let mut inspection = inspection_from_summary(loaded.summary());
    inspection.alias = resolved.alias;
    Ok(inspection)
}

pub fn doctor(config: RunnerConfig) -> Result<DoctorReport, RunnerError> {
    let sim_root = sim_root_from_lab_root(&config.lab_root);
    let catalog = ScenarioCatalog::from_lab_root(&config.lab_root);
    let mut checks = Vec::new();

    checks.push(if sim_root.exists() {
        DoctorCheck::ok(
            "rocm-oxide-sim sibling",
            format!("found {}", sim_root.display()),
        )
    } else {
        DoctorCheck::error(
            "rocm-oxide-sim sibling",
            format!("missing {}", sim_root.display()),
        )
    });

    let sim_manifest = sim_root.join("Cargo.toml");
    checks.push(if sim_manifest.exists() {
        DoctorCheck::ok("sim Cargo manifest", sim_manifest.display().to_string())
    } else {
        DoctorCheck::error("sim Cargo manifest", sim_manifest.display().to_string())
    });

    let built_in_count = catalog
        .built_ins()
        .iter()
        .filter(|scenario| sim_root.join(scenario.path).exists())
        .count();
    checks.push(if built_in_count == catalog.built_ins().len() {
        DoctorCheck::ok(
            "built-in scenarios",
            format!("{built_in_count} built-in scenarios available"),
        )
    } else {
        DoctorCheck::warn(
            "built-in scenarios",
            format!(
                "{built_in_count}/{} built-in scenarios available",
                catalog.built_ins().len()
            ),
        )
    });

    checks.push(DoctorCheck::ok(
        "cpu-only checks",
        "scenario inspection and CPU preview dataset generation do not require ROCm",
    ));

    let rocm_oxide = config.lab_root.join("../ROCm-Oxide");
    checks.push(if rocm_oxide.exists() {
        DoctorCheck::ok("ROCm-Oxide sibling", rocm_oxide.display().to_string())
    } else {
        DoctorCheck::warn("ROCm-Oxide sibling", rocm_oxide.display().to_string())
    });

    checks.push(DoctorCheck::ok(
        "rocm feature",
        if cfg!(feature = "rocm") {
            "built with rocm feature; GPU checks require local ROCm/HIP and AMD GPU access"
        } else {
            "not built with rocm feature; CPU preview path is active"
        },
    ));

    Ok(DoctorReport { checks })
}

pub fn generate_dataset(request: DatasetRequest) -> Result<DatasetRun, RunnerError> {
    let project = project_for_runner(&request.config);
    let scenario_ref = request.scenario.clone();
    let report = run_lab_scenario(
        &project,
        RunRequest {
            scenario: selection_from_scenario_ref(request.scenario),
            backend: BackendPreference::CpuPreview,
            output_dir: Some(request.out.clone()),
            frame_count: Some(request.frames.max(1)),
            overwrite: request.overwrite,
        },
    )?;
    let command_report = CommandRunReport::new("dataset", ReportStatus::Success)
        .with_scenario(report_scenario(&scenario_ref, &report))
        .with_dataset(DatasetSummary {
            path: report.output_dir.clone(),
            frame_count: report.frame_count,
            manifest_path: Some(report.manifest_path.clone()),
        })
        .with_artifact(artifact_for("manifest", &report.manifest_path)?)
        .with_message(format!("generated {} frames", report.frame_count));
    let report_path = report.output_dir.join("report.json");
    write_command_report(&report_path, &command_report)?;
    Ok(DatasetRun {
        report,
        command_report,
        report_path,
    })
}

pub fn render_one(request: RenderOneRequest) -> Result<RenderOneRun, RunnerError> {
    prepare_output_dir(&request.out, request.overwrite)?;
    let dataset_dir = request.out.join("_dataset");
    let dataset = generate_dataset(DatasetRequest {
        config: request.config,
        scenario: request.scenario.clone(),
        frames: 1,
        out: dataset_dir.clone(),
        overwrite: true,
    })?;
    let mut command_report = CommandRunReport::new("render-one", ReportStatus::Success)
        .with_scenario(report_scenario(&request.scenario, &dataset.report))
        .with_message("rendered one preview frame");

    for (name, source, target) in [
        ("rgb", "rgb/frame_000001.ppm", "rgb.ppm"),
        (
            "depth_preview",
            "depth_preview/frame_000001.pgm",
            "depth_preview.pgm",
        ),
        (
            "segmentation_preview",
            "segmentation_preview/frame_000001.ppm",
            "segmentation_preview.ppm",
        ),
        (
            "lidar_preview",
            "lidar_preview/frame_000001.pgm",
            "lidar_preview.pgm",
        ),
    ] {
        let source = dataset_dir.join(source);
        if source.exists() {
            let target = request.out.join(target);
            fs::copy(&source, &target).map_err(|source| RunnerError::Io {
                path: target.clone(),
                source,
            })?;
            command_report = command_report.with_artifact(artifact_for(name, &target)?);
        }
    }

    let report_path = request.out.join("report.json");
    write_command_report(&report_path, &command_report)?;
    Ok(RenderOneRun {
        command_report,
        report_path,
        output_dir: request.out,
    })
}

pub fn validate_dataset(request: ValidateDatasetRequest) -> Result<ValidationRun, RunnerError> {
    let validation = sim_datasets::validate_dataset(&request.dataset)?;
    let report = CommandRunReport::new("validate", ReportStatus::Success)
        .with_dataset(DatasetSummary {
            path: request.dataset,
            frame_count: validation.frame_count,
            manifest_path: None,
        })
        .with_message(format!("validated {} frames", validation.frame_count));
    Ok(ValidationRun {
        frame_count: validation.frame_count,
        report,
    })
}

pub fn run_lab_scenario(
    project: &LabProject,
    request: RunRequest,
) -> Result<RunReport, RunnerError> {
    if request.backend == BackendPreference::Rocm {
        return Err(RunnerError::RocmBackendNotWired);
    }

    let loaded = load_scenario(project, request.scenario)?;
    let scenario_sensor_count = loaded.config.rig.mounts.len();
    let mut config = loaded.config.dataset_config();
    if let Some(frame_count) = request.frame_count {
        config.frame_count = frame_count.max(1);
    }
    let output_dir = request
        .output_dir
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                project.resolve_project_path(path)
            }
        })
        .unwrap_or_else(|| {
            project
                .output_root()
                .join(sanitize_path_segment(&loaded.config.name))
        });
    config.output_dir = output_dir.clone();
    prepare_output_dir(&output_dir, request.overwrite)?;

    let scene = load_scene(&loaded.config.scene_path)?;
    let object_ids = scene_object_ids(&scene);
    let backend_label = BackendPreference::CpuPreview.label().to_string();
    let mut writer = DatasetWriter::new_with_config(
        &output_dir,
        config.clone(),
        config.scene_path.as_ref().map(path_to_string),
        Some(path_to_string(&loaded.path)),
        backend_label.clone(),
        object_ids.clone(),
    )?;
    writer.set_scenario(loaded.config.manifest_metadata());

    render_cpu_preview_dataset(&loaded.config, &scene, &object_ids, &config, &mut writer)?;
    let manifest = writer.finish()?;

    Ok(RunReport {
        project_name: project.name().to_string(),
        scenario_name: loaded.config.name,
        scenario_path: loaded.path,
        scene_path: config.scene_path.unwrap_or_default(),
        backend_label,
        output_dir: output_dir.clone(),
        manifest_path: output_dir.join("dataset_manifest.json"),
        frame_count: manifest.frame_count,
        sensor_count: scenario_sensor_count,
    })
}

fn render_cpu_preview_dataset(
    scenario: &sim_datasets::ScenarioConfig,
    base_scene: &Scene,
    object_ids: &[sim_sensors::ObjectIdMetadata],
    config: &sim_datasets::DatasetConfig,
    writer: &mut DatasetWriter,
) -> Result<(), RunnerError> {
    for frame_index in 1..=config.frame_count {
        let timestamp_seconds = (frame_index - 1) as f64 / 30.0;
        let mut camera = scenario
            .primary_camera()
            .map(|(_mount, camera)| camera)
            .unwrap_or_else(|| {
                camera_for_dataset_frame(
                    &config.camera_path,
                    frame_index,
                    config.frame_count,
                    config.width,
                    config.height,
                    config.seed,
                )
            })
            .with_resolution(config.width, config.height);
        camera = randomize_camera_for_frame(
            camera,
            &config.domain_randomization,
            config.seed,
            frame_index as u64,
        );
        let randomized = randomize_scene_for_frame(
            base_scene,
            &config.domain_randomization,
            config.seed,
            frame_index as u64,
        );
        let sensor = RgbCameraSensor::new("rgb-main", camera);
        let sensor_id = scenario
            .primary_camera()
            .map(|(mount, _camera)| mount.name.as_str())
            .unwrap_or(sensor.id());
        let paths = frame_output_paths_for_config(frame_index as u64, config);
        let mut metadata = DatasetFrameMetadata::new(
            frame_index as u64,
            timestamp_seconds,
            sensor_id,
            config.seed,
            &config.camera_path,
            sensor.camera(),
            &paths,
            config.scene_path.as_ref().map(path_to_string),
            object_ids.to_vec(),
            Some("cpu-preview".to_string()),
        )
        .with_scenario(ScenarioFrameMetadata::from_scenario(scenario));
        if config.lidar.enabled {
            metadata = metadata.with_lidar(LidarFrameMetadata::new(config.lidar, &paths));
        }
        if config.domain_randomization.enabled {
            metadata = metadata.with_randomization(randomized.metadata);
        }

        let images = SensorImageSet::synthetic_preview(
            sensor.intrinsics().width,
            sensor.intrinsics().height,
            frame_index as u64,
        );
        let lidar = lidar_config_for_frame(config, scenario).map(|config| {
            synthetic_lidar_frame(
                config,
                frame_index as u64,
                sim_sensors::FrameMetadata::new(
                    frame_index as u64,
                    timestamp_seconds,
                    "lidar-main",
                ),
            )
        });
        writer.write_dataset_outputs(frame_index as u64, &images, lidar.as_ref(), &metadata)?;
    }
    Ok(())
}

fn lidar_config_for_frame(
    config: &sim_datasets::DatasetConfig,
    scenario: &sim_datasets::ScenarioConfig,
) -> Option<sim_sensors::LidarConfig> {
    if !config.lidar.enabled {
        return None;
    }
    scenario
        .primary_lidar()
        .map(|(_mount, lidar)| lidar)
        .or_else(|| Some(config.lidar.to_lidar_config()))
}

fn load_scene(path: &Path) -> Result<Scene, RunnerError> {
    let text = fs::read_to_string(path).map_err(|source| RunnerError::ReadScene {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str::<Scene>(&text).map_err(|source| RunnerError::ParseScene {
        path: path.to_path_buf(),
        source,
    })
}

fn prepare_output_dir(path: &Path, overwrite: bool) -> Result<(), RunnerError> {
    if path.exists() {
        let mut entries = fs::read_dir(path).map_err(|source| RunnerError::PrepareOutput {
            path: path.to_path_buf(),
            source,
        })?;
        if entries.next().is_some() {
            if !overwrite {
                return Err(RunnerError::OutputExists(path.to_path_buf()));
            }
            fs::remove_dir_all(path).map_err(|source| RunnerError::PrepareOutput {
                path: path.to_path_buf(),
                source,
            })?;
        }
    }
    fs::create_dir_all(path).map_err(|source| RunnerError::PrepareOutput {
        path: path.to_path_buf(),
        source,
    })
}

fn sanitize_path_segment(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            output.push(character);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "scenario".to_string()
    } else {
        output
    }
}

fn path_to_string(path: &PathBuf) -> String {
    path.display().to_string()
}

fn report_scenario(scenario_ref: &ScenarioRef, run: &RunReport) -> ReportScenarioSummary {
    ReportScenarioSummary {
        alias: match scenario_ref {
            ScenarioRef::BuiltIn { alias } => Some(alias.clone()),
            ScenarioRef::Path { .. } => None,
        },
        path: run.scenario_path.clone(),
        name: Some(run.scenario_name.clone()),
    }
}

fn artifact_for(name: &str, path: &Path) -> Result<ArtifactSummary, RunnerError> {
    let metadata = fs::metadata(path).map_err(|source| RunnerError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(ArtifactSummary::new(
        name,
        path.to_path_buf(),
        metadata.len(),
    ))
}

fn write_command_report(path: &Path, report: &CommandRunReport) -> Result<(), RunnerError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| RunnerError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = report.to_json_pretty()?;
    fs::write(path, json).map_err(|source| RunnerError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn project_for_runner(config: &RunnerConfig) -> LabProject {
    let mut project = LabProject {
        name: "ROCm-Oxide Robotics Lab".to_string(),
        description: None,
        scenarios: Vec::new(),
        dataset_jobs: Vec::new(),
        render_jobs: Vec::new(),
        output: lab_project::OutputConfig::default(),
        runtime: lab_project::RuntimeConfig::default(),
    };
    project.set_project_root(config.lab_root.clone());
    project
}

fn inspection_from_summary(summary: ScenarioSummary) -> ScenarioInspection {
    ScenarioInspection {
        alias: None,
        name: summary.name,
        path: summary.path,
        scene_path: summary.scene_path,
        rig_name: summary.rig_name,
        sensor_count: summary.sensor_count,
        camera_count: summary.camera_count,
        lidar_count: summary.lidar_count,
        frame_count: summary.frame_count,
        width: summary.width,
        height: summary.height,
    }
}

impl DoctorCheck {
    fn ok(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: DoctorStatus::Ok,
            message: message.into(),
        }
    }

    fn warn(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: DoctorStatus::Warn,
            message: message.into(),
        }
    }

    fn error(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: DoctorStatus::Error,
            message: message.into(),
        }
    }
}
