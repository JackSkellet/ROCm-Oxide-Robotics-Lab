//! Orchestration layer for the robotics lab CLI.

use lab_project::{Job, LabProject, RobotBodyPrimitive, RobotConfig, RuntimeBackend, ScenarioRef};
use lab_report::{
    ArtifactSummary, DatasetSummary, JobRunReport, MaterializationReport, MountedSensorSummary,
    ProjectRunReport, ReportStatus, RobotBodySummary, RobotSummary, RunReport as CommandRunReport,
    ScenarioSummary as ReportScenarioSummary,
};
use lab_scenarios::{
    ScenarioCatalog, ScenarioError, ScenarioSelection, ScenarioSummary, load_scenario,
    load_scenario_path, selection_from_scenario_ref, sim_root_from_lab_root,
};
use serde::{Deserialize, Serialize};
use sim_core::{Scene, Transform};
use sim_datasets::{
    DatasetFrameMetadata, DatasetWriter, LidarFrameMetadata, ScenarioConfig, ScenarioFrameMetadata,
    SensorImageSet, camera_for_dataset_frame, frame_output_paths_for_config,
    randomize_camera_for_frame, randomize_scene_for_frame, synthetic_lidar_frame,
};
use sim_sensors::{FrameMetadata, LidarFrame, RgbCameraSensor, scene_object_ids};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitStatus, Stdio};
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
    #[error("output file `{0}` already exists; pass --overwrite to replace it")]
    OutputFileExists(PathBuf),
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
    #[error("ROCm backend requested but robotics_lab was not built with `--features rocm`")]
    RocmFeatureDisabled,
    #[error("ROCm backend failed: {0}")]
    Rocm(#[from] sim_render_rocm::RocmRenderError),
    #[error("project validation job `{job}` references unknown dataset job `{dataset_job}`")]
    MissingDatasetJob { job: String, dataset_job: String },
    #[error("project validation job `{job}` must set either dataset_job or dataset")]
    MissingValidationDataset { job: String },
    #[error("project job `{job}` failed: {message}")]
    ProjectJobFailed { job: String, message: String },
    #[error("live preview currently requires --backend rocm")]
    PreviewRequiresRocm,
    #[error("sim_viewer is unavailable under rocm-oxide-sim path `{path}`")]
    SimViewerUnavailable { path: PathBuf },
    #[error("project preview needs --scenario; available scenarios: {available:?}")]
    PreviewScenarioRequired { available: Vec<String> },
    #[error("unsupported preview mode `{0}`")]
    InvalidPreviewMode(String),
    #[error("preview process exited unsuccessfully: {status}")]
    PreviewProcessFailed { status: String },
    #[error(
        "robot `{robot}` references sensor rig `{sensor_rig}`, but no loaded project scenario exposes that rig; available rigs: {available:?}"
    )]
    MissingRobotSensorRig {
        robot: String,
        sensor_rig: String,
        available: Vec<String>,
    },
    #[error("unknown robot `{robot}`; available robots: {available:?}")]
    UnknownRobot {
        robot: String,
        available: Vec<String>,
    },
    #[error("materialization requires a robot, but the project has no robot configs")]
    MaterializationRequiresRobot,
    #[error(
        "materialization requires --robot because multiple robots are available: {available:?}"
    )]
    MaterializationRobotRequired { available: Vec<String> },
    #[error(
        "materialization output path is required; pass --out or set materialization.default_output"
    )]
    MissingMaterializationOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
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

impl From<RuntimeBackend> for BackendPreference {
    fn from(value: RuntimeBackend) -> Self {
        match value {
            RuntimeBackend::CpuPreview => Self::CpuPreview,
            RuntimeBackend::Rocm => Self::Rocm,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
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
    pub backend: BackendPreference,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub backend: BackendPreference,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderOneRun {
    pub command_report: CommandRunReport,
    pub report_path: PathBuf,
    pub output_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateDatasetRequest {
    pub dataset: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationRun {
    pub frame_count: u32,
    pub report: CommandRunReport,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDryRunRequest {
    pub project: LabProject,
    pub backend_override: Option<BackendPreference>,
    pub run_id: Option<String>,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDryRunPlan {
    pub project_name: String,
    pub backend: BackendPreference,
    pub run_id: String,
    pub output_root: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robot: Option<RobotSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
    pub jobs: Vec<ProjectJobPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectJobPlan {
    pub index: usize,
    pub name: String,
    pub kind: String,
    pub scenario: Option<ScenarioRef>,
    pub output_dir: PathBuf,
    pub output_exists: bool,
    pub overwrite_required: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRunRequest {
    pub project: LabProject,
    pub backend_override: Option<BackendPreference>,
    pub run_id: Option<String>,
    pub overwrite: bool,
    pub continue_on_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PreviewMode {
    Rgb,
    Depth,
    Segmentation,
}

impl PreviewMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rgb => "rgb",
            Self::Depth => "depth",
            Self::Segmentation => "segmentation",
        }
    }

    pub fn from_label(value: &str) -> Result<Self, RunnerError> {
        match value {
            "rgb" => Ok(Self::Rgb),
            "depth" => Ok(Self::Depth),
            "segmentation" => Ok(Self::Segmentation),
            other => Err(RunnerError::InvalidPreviewMode(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRequest {
    pub config: RunnerConfig,
    pub scenario: ScenarioRef,
    pub backend: BackendPreference,
    pub mode: PreviewMode,
    pub frames: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectPreviewRequest {
    pub project: LabProject,
    pub scenario: Option<String>,
    pub backend_override: Option<BackendPreference>,
    pub mode_override: Option<PreviewMode>,
    pub frames: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaterializeScenarioRequest {
    pub project: LabProject,
    pub source_project: PathBuf,
    pub scenario: Option<String>,
    pub robot: Option<String>,
    pub out: Option<PathBuf>,
    pub overwrite: bool,
    pub dry_run: bool,
    pub metadata_out: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterializedScenarioRun {
    pub project_name: String,
    pub source_project: PathBuf,
    pub source_scenario_alias: Option<String>,
    pub source_scenario_path: PathBuf,
    pub robot_name: String,
    pub rig_name: String,
    pub sensor_count: usize,
    pub output_path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_path: Option<PathBuf>,
    pub overwrite: bool,
    pub dry_run: bool,
    pub report: MaterializationReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewPlan {
    pub scenario_alias: Option<String>,
    pub scenario_path: PathBuf,
    pub backend: BackendPreference,
    pub mode: PreviewMode,
    pub frames: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sim_repo_path: PathBuf,
    pub command: Option<SimViewerCommand>,
    pub report_path: Option<PathBuf>,
    pub dry_run: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewRun {
    pub plan: PreviewPlan,
    pub exit_status: Option<String>,
    pub report_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewReport {
    pub scenario_alias: Option<String>,
    pub scenario_path: PathBuf,
    pub backend: String,
    pub mode: String,
    pub frames: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub command: Option<String>,
    pub exit_status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimViewerCommand {
    pub sim_repo_path: PathBuf,
    pub scenario_path: PathBuf,
    pub mode: PreviewMode,
    pub frames: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl SimViewerCommand {
    pub fn cargo_args(&self) -> Vec<String> {
        let mut args = vec![
            "run".to_string(),
            "-p".to_string(),
            "sim_viewer".to_string(),
            "--features".to_string(),
            "rocm".to_string(),
            "--".to_string(),
            "--scenario".to_string(),
            self.scenario_path.display().to_string(),
            "--mode".to_string(),
            self.mode.label().to_string(),
        ];
        if let Some(frames) = self.frames {
            args.push("--frames".to_string());
            args.push(frames.to_string());
        }
        if let Some(width) = self.width {
            args.push("--width".to_string());
            args.push(width.to_string());
        }
        if let Some(height) = self.height {
            args.push("--height".to_string());
            args.push(height.to_string());
        }
        args
    }

    pub fn display_command(&self) -> String {
        format!(
            "cd {} && cargo {}",
            self.sim_repo_path.display(),
            self.cargo_args().join(" ")
        )
    }

    fn status(&self) -> Result<ExitStatus, RunnerError> {
        ProcessCommand::new("cargo")
            .args(self.cargo_args())
            .current_dir(&self.sim_repo_path)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|source| RunnerError::Io {
                path: self.sim_repo_path.clone(),
                source,
            })
    }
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

    let sim_viewer_manifest = sim_root.join("apps/sim_viewer/Cargo.toml");
    checks.push(if sim_viewer_manifest.exists() {
        DoctorCheck::ok(
            "sim_viewer package",
            sim_viewer_manifest.display().to_string(),
        )
    } else {
        DoctorCheck::error(
            "sim_viewer package",
            sim_viewer_manifest.display().to_string(),
        )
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
        "cpu-preview backend",
        "available; scenario inspection and deterministic preview output do not require ROCm",
    ));

    checks.push(if sim_viewer_manifest.exists() && built_in_count > 0 {
        DoctorCheck::ok(
            "preview command",
            "can construct sim_viewer launch commands; doctor does not run the GPU viewer",
        )
    } else {
        DoctorCheck::warn(
            "preview command",
            "sim_viewer command construction needs the simulator package and scenario files",
        )
    });

    let example_project = config
        .lab_root
        .join("examples/projects/basic_lab_project.json");
    checks.push(if example_project.exists() {
        DoctorCheck::ok("example project", example_project.display().to_string())
    } else {
        DoctorCheck::error("example project", example_project.display().to_string())
    });

    let robot_project = config
        .lab_root
        .join("examples/projects/robot_sensor_project.json");
    if robot_project.exists() {
        match LabProject::load(&robot_project) {
            Ok(project) => match robot_summaries(&project) {
                Ok(robots) if robots.is_empty() => checks.push(DoctorCheck::warn(
                    "robot materialization example",
                    "robot_sensor_project.json loaded, but no robots are configured",
                )),
                Ok(robots) => {
                    checks.push(DoctorCheck::ok(
                        "robot materialization example",
                        format!(
                            "resolved {} robot config(s); materialize-scenario can inspect mounted rigs",
                            robots.len()
                        ),
                    ));
                    let output = project
                        .materialization
                        .default_output
                        .as_ref()
                        .map(|path| project.resolve_project_path(path))
                        .unwrap_or_else(|| {
                            config.lab_root.join("target/materialized_scenario.json")
                        });
                    checks.push(materialization_output_check(&output));
                }
                Err(err) => checks.push(DoctorCheck::warn(
                    "robot materialization example",
                    format!("robot_sensor_project.json loaded, but rig resolution failed: {err}"),
                )),
            },
            Err(err) => checks.push(DoctorCheck::warn(
                "robot materialization example",
                format!("failed to load {}: {err}", robot_project.display()),
            )),
        }
    } else {
        checks.push(DoctorCheck::warn(
            "robot materialization example",
            format!("missing {}", robot_project.display()),
        ));
    }

    let rocm_oxide = config.lab_root.join("../ROCm-Oxide");
    checks.push(if rocm_oxide.exists() {
        DoctorCheck::ok("ROCm-Oxide sibling", rocm_oxide.display().to_string())
    } else {
        DoctorCheck::warn("ROCm-Oxide sibling", rocm_oxide.display().to_string())
    });

    checks.push(DoctorCheck::ok(
        "rocm feature",
        if cfg!(feature = "rocm") {
            "compiled in; GPU checks still require local ROCm/HIP and AMD GPU access"
        } else {
            "not compiled in; --backend rocm will be refused without silent fallback"
        },
    ));

    Ok(DoctorReport { checks })
}

pub fn generate_dataset(request: DatasetRequest) -> Result<DatasetRun, RunnerError> {
    let project = project_for_runner(&request.config);
    generate_dataset_for_project(
        &project,
        request.scenario,
        request.frames,
        request.out,
        request.backend,
        request.overwrite,
    )
}

fn generate_dataset_for_project(
    project: &LabProject,
    scenario: ScenarioRef,
    frames: u32,
    out: PathBuf,
    backend: BackendPreference,
    overwrite: bool,
) -> Result<DatasetRun, RunnerError> {
    let scenario_ref = scenario.clone();
    let report = run_lab_scenario(
        project,
        RunRequest {
            scenario: selection_from_scenario_ref(scenario),
            backend,
            output_dir: Some(out.clone()),
            frame_count: Some(frames.max(1)),
            overwrite,
        },
    )?;
    let command_report = CommandRunReport::new("dataset", ReportStatus::Success)
        .with_scenario(report_scenario(&scenario_ref, &report))
        .with_dataset(DatasetSummary {
            path: report.output_dir.clone(),
            frame_count: report.frame_count,
            manifest_path: Some(report.manifest_path.clone()),
        });
    let command_report = command_report
        .with_robots(report.robots.clone())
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
    let project = project_for_runner(&request.config);
    render_one_for_project(
        &project,
        request.scenario,
        request.out,
        request.backend,
        request.overwrite,
    )
}

fn render_one_for_project(
    project: &LabProject,
    scenario: ScenarioRef,
    out: PathBuf,
    backend: BackendPreference,
    overwrite: bool,
) -> Result<RenderOneRun, RunnerError> {
    let out = project.resolve_project_path(out);
    prepare_output_dir(&out, overwrite)?;
    let dataset_dir = out.join("_dataset");
    let dataset = generate_dataset_for_project(
        project,
        scenario.clone(),
        1,
        dataset_dir.clone(),
        backend,
        true,
    )?;
    let mut command_report = CommandRunReport::new("render-one", ReportStatus::Success)
        .with_scenario(report_scenario(&scenario, &dataset.report))
        .with_robots(dataset.report.robots.clone())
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
            let target = out.join(target);
            fs::copy(&source, &target).map_err(|source| RunnerError::Io {
                path: target.clone(),
                source,
            })?;
            command_report = command_report.with_artifact(artifact_for(name, &target)?);
        }
    }

    let report_path = out.join("report.json");
    write_command_report(&report_path, &command_report)?;
    Ok(RenderOneRun {
        command_report,
        report_path,
        output_dir: out,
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

pub fn plan_preview(request: PreviewRequest) -> Result<PreviewPlan, RunnerError> {
    let sim_repo_path = normalize_existing_path(absolute_path(sim_root_from_lab_root(
        &request.config.lab_root,
    )));
    ensure_sim_viewer_available(&sim_repo_path)?;
    let catalog = ScenarioCatalog::from_lab_root(&request.config.lab_root);
    let resolved = catalog.resolve_scenario_ref(&request.scenario)?;
    build_preview_plan(PreviewPlanInput {
        scenario_alias: resolved.alias,
        scenario_path: normalize_existing_path(absolute_path(resolved.path)),
        sim_repo_path,
        backend: request.backend,
        mode: request.mode,
        frames: request.frames,
        width: request.width,
        height: request.height,
        dry_run: request.dry_run,
        report_root: absolute_path(request.config.lab_root.join("target/lab_preview")),
        robots: Vec::new(),
    })
}

pub fn plan_project_preview(request: ProjectPreviewRequest) -> Result<PreviewPlan, RunnerError> {
    let backend = request
        .backend_override
        .or_else(|| request.project.preview.backend.map(BackendPreference::from))
        .unwrap_or_else(|| request.project.runtime.backend.into());
    let mode = match request.mode_override {
        Some(mode) => mode,
        None => request
            .project
            .preview
            .default_mode
            .as_deref()
            .map(PreviewMode::from_label)
            .transpose()?
            .unwrap_or(PreviewMode::Rgb),
    };
    let scenario = project_preview_scenario(&request.project, request.scenario)?;
    let sim_repo_path =
        normalize_existing_path(absolute_path(request.project.sim_workspace_path()));
    ensure_sim_viewer_available(&sim_repo_path)?;
    let loaded = load_scenario(
        &request.project,
        selection_from_scenario_ref(scenario.clone()),
    )?;
    let robots = robot_summaries_for_scenario_config(&request.project, &loaded.config)?;

    build_preview_plan(PreviewPlanInput {
        scenario_alias: match scenario {
            ScenarioRef::BuiltIn { alias } => Some(alias),
            ScenarioRef::Path { .. } => None,
        },
        scenario_path: normalize_existing_path(absolute_path(loaded.path)),
        sim_repo_path,
        backend,
        mode,
        frames: request.frames,
        width: request.width,
        height: request.height,
        dry_run: request.dry_run,
        report_root: absolute_path(PathBuf::from("target/lab_preview")),
        robots,
    })
}

pub fn run_preview(request: PreviewRequest) -> Result<PreviewRun, RunnerError> {
    run_preview_plan(plan_preview(request)?)
}

pub fn run_project_preview(request: ProjectPreviewRequest) -> Result<PreviewRun, RunnerError> {
    run_preview_plan(plan_project_preview(request)?)
}

pub fn materialize_scenario(
    request: MaterializeScenarioRequest,
) -> Result<MaterializedScenarioRun, RunnerError> {
    let robot = select_materialization_robot(&request.project, request.robot.as_deref())?;
    let scenario_ref = project_preview_scenario(&request.project, request.scenario.clone())?;
    let loaded = load_scenario(
        &request.project,
        selection_from_scenario_ref(scenario_ref.clone()),
    )?;
    if robot.sensor_rig.as_str() != loaded.config.rig.name {
        return Err(RunnerError::MissingRobotSensorRig {
            robot: robot.name.clone(),
            sensor_rig: robot.sensor_rig.to_string(),
            available: vec![loaded.config.rig.name.clone()],
        });
    }

    let output_path = materialization_output_path(&request.project, request.out.as_ref())?;
    let report_path = request
        .metadata_out
        .as_ref()
        .map(|path| absolute_path(request.project.resolve_project_path(path)))
        .or_else(|| (!request.dry_run).then(|| default_materialization_report_path(&output_path)));

    if output_path.exists() && !request.overwrite && !request.dry_run {
        return Err(RunnerError::OutputFileExists(output_path));
    }

    let materialized = materialized_scenario_config(&loaded.config, &robot);
    let mounted_sensors = materialized_sensor_summaries(&materialized);
    let report = MaterializationReport {
        source_project: absolute_path(request.source_project),
        source_scenario: ReportScenarioSummary {
            alias: match &scenario_ref {
                ScenarioRef::BuiltIn { alias } => Some(alias.clone()),
                ScenarioRef::Path { .. } => None,
            },
            path: loaded.path.clone(),
            name: Some(loaded.config.name.clone()),
        },
        robot: robot.name.clone(),
        rig: loaded.config.rig.name.clone(),
        output_scenario_path: output_path.clone(),
        overwrite: request.overwrite,
        dry_run: request.dry_run,
        sensors: mounted_sensors,
        messages: vec![
            "materialized robot base, rig base, and sensor mount transforms".to_string(),
            "robot body metadata is not rendered or simulated".to_string(),
        ],
    };

    if !request.dry_run {
        write_materialized_scenario(&output_path, &materialized)?;
        if let Some(path) = &report_path {
            write_materialization_report(path, &report)?;
        }
    }

    Ok(MaterializedScenarioRun {
        project_name: request.project.name().to_string(),
        source_project: report.source_project.clone(),
        source_scenario_alias: match scenario_ref {
            ScenarioRef::BuiltIn { alias } => Some(alias),
            ScenarioRef::Path { .. } => None,
        },
        source_scenario_path: loaded.path,
        robot_name: robot.name,
        rig_name: materialized.rig.name,
        sensor_count: materialized.rig.mounts.len(),
        output_path,
        report_path,
        overwrite: request.overwrite,
        dry_run: request.dry_run,
        report,
    })
}

fn run_preview_plan(plan: PreviewPlan) -> Result<PreviewRun, RunnerError> {
    if plan.dry_run {
        return Ok(PreviewRun {
            report_path: None,
            exit_status: None,
            plan,
        });
    }
    if plan.backend == BackendPreference::CpuPreview {
        return Err(RunnerError::PreviewRequiresRocm);
    }
    ensure_backend_compiled(plan.backend)?;
    let command = plan
        .command
        .clone()
        .ok_or(RunnerError::PreviewRequiresRocm)?;
    let status = command.status()?;
    let exit_status = exit_status_label(status);
    let report_path = if plan.frames.is_some() {
        Some(write_preview_report(&plan, Some(exit_status.clone()))?)
    } else {
        None
    };
    if !status.success() {
        return Err(RunnerError::PreviewProcessFailed {
            status: exit_status,
        });
    }
    Ok(PreviewRun {
        plan,
        exit_status: Some(exit_status),
        report_path,
    })
}

pub fn dry_run_project(request: ProjectDryRunRequest) -> Result<ProjectDryRunPlan, RunnerError> {
    let backend = project_backend(&request.project, request.backend_override);
    ensure_backend_compiled(backend)?;
    let robots = robot_summaries(&request.project)?;
    let run_id = request.run_id.unwrap_or_else(default_run_id);
    let output_root = project_run_root(&request.project, &run_id);
    let overwrite = request.overwrite || request.project.output.overwrite;
    let jobs = request
        .project
        .ordered_jobs()
        .into_iter()
        .enumerate()
        .map(|(index, job)| {
            let output_dir = project_job_output_dir(&output_root, index, job.kind());
            let output_exists = output_dir.exists();
            ProjectJobPlan {
                index,
                name: job.name().to_string(),
                kind: job.kind().to_string(),
                scenario: job_scenario(&job),
                output_dir,
                output_exists,
                overwrite_required: output_exists && !overwrite,
            }
        })
        .collect();

    Ok(ProjectDryRunPlan {
        project_name: request.project.name().to_string(),
        backend,
        run_id,
        output_root,
        robot: robots.first().cloned(),
        robots,
        jobs,
    })
}

pub fn run_project(request: ProjectRunRequest) -> Result<ProjectRunReport, RunnerError> {
    let backend = project_backend(&request.project, request.backend_override);
    ensure_backend_compiled(backend)?;
    let robots = robot_summaries(&request.project)?;
    let run_id = request.run_id.unwrap_or_else(default_run_id);
    let output_root = project_run_root(&request.project, &run_id);
    prepare_output_dir(
        &output_root,
        request.overwrite || request.project.output.overwrite,
    )?;

    let jobs = request.project.ordered_jobs();
    let mut dataset_outputs = BTreeMap::<String, PathBuf>::new();
    let mut job_reports = Vec::new();
    let mut run_status = ReportStatus::Success;

    for (index, job) in jobs.iter().enumerate() {
        let output_dir = project_job_output_dir(&output_root, index, job.kind());
        let result = run_project_job(
            &request.project,
            job,
            index,
            output_dir,
            backend,
            &dataset_outputs,
        );

        match result {
            Ok((job_report, dataset_output)) => {
                if let Some(dataset_output) = dataset_output {
                    dataset_outputs.insert(job.name().to_string(), dataset_output);
                }
                job_reports.push(job_report);
            }
            Err(err) => {
                run_status = ReportStatus::Failed;
                let message = err.to_string();
                let report_path =
                    project_job_output_dir(&output_root, index, job.kind()).join("report.json");
                let failure = JobRunReport {
                    index,
                    name: job.name().to_string(),
                    kind: job.kind().to_string(),
                    status: "failed".to_string(),
                    output_dir: project_job_output_dir(&output_root, index, job.kind()),
                    report_path,
                    artifacts: Vec::new(),
                    error: Some(message.clone()),
                };
                job_reports.push(failure);
                if !request.continue_on_error {
                    let report = write_project_run_report(
                        &output_root,
                        &request.project,
                        backend,
                        &run_id,
                        run_status,
                        robots.clone(),
                        job_reports,
                    )?;
                    return Err(RunnerError::ProjectJobFailed {
                        job: job.name().to_string(),
                        message: format!(
                            "{message}; partial report written to {}",
                            report.output_root.join("run_report.json").display()
                        ),
                    });
                }
            }
        }
    }

    write_project_run_report(
        &output_root,
        &request.project,
        backend,
        &run_id,
        run_status,
        robots,
        job_reports,
    )
}

pub fn run_lab_scenario(
    project: &LabProject,
    request: RunRequest,
) -> Result<RunReport, RunnerError> {
    let loaded = load_scenario(project, request.scenario)?;
    let scenario_sensor_count = loaded.config.rig.mounts.len();
    let robots = robot_summaries_for_scenario_config(project, &loaded.config)?;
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
    let backend = RenderBackend::new(request.backend)?;
    prepare_output_dir(&output_dir, request.overwrite)?;

    let scene = load_scene(&loaded.config.scene_path)?;
    let object_ids = scene_object_ids(&scene);
    let backend_label = backend.label().to_string();
    let mut writer = DatasetWriter::new_with_config(
        &output_dir,
        config.clone(),
        config.scene_path.as_ref().map(path_to_string),
        Some(path_to_string(&loaded.path)),
        backend_label.clone(),
        object_ids.clone(),
    )?;
    writer.set_scenario(loaded.config.manifest_metadata());

    render_dataset_with_backend(
        &loaded.config,
        &scene,
        &object_ids,
        &config,
        &backend,
        &mut writer,
    )?;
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
        robots,
    })
}

fn render_dataset_with_backend(
    scenario: &sim_datasets::ScenarioConfig,
    base_scene: &Scene,
    object_ids: &[sim_sensors::ObjectIdMetadata],
    config: &sim_datasets::DatasetConfig,
    backend: &RenderBackend,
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

        let rendered = backend.render_frame(
            &randomized.scene,
            &sensor,
            lidar_config_for_frame(config, scenario),
            frame_index as u64,
            timestamp_seconds,
        );
        let rendered = rendered?;
        writer.write_dataset_outputs(
            frame_index as u64,
            &rendered.images,
            rendered.lidar.as_ref(),
            &metadata,
        )?;
    }
    Ok(())
}

struct RenderedFrame {
    images: SensorImageSet,
    lidar: Option<LidarFrame>,
}

enum RenderBackend {
    CpuPreview,
    #[cfg(feature = "rocm")]
    Rocm {
        renderer: sim_render_rocm::RocmSensorRenderer,
        backend_label: String,
    },
}

impl RenderBackend {
    fn new(preference: BackendPreference) -> Result<Self, RunnerError> {
        match preference {
            BackendPreference::CpuPreview => Ok(Self::CpuPreview),
            BackendPreference::Rocm => Self::new_rocm(),
        }
    }

    #[cfg(feature = "rocm")]
    fn new_rocm() -> Result<Self, RunnerError> {
        let renderer = sim_render_rocm::RocmSensorRenderer::new()?;
        let backend_label = format!("rocm:{}", renderer.device_arch());
        Ok(Self::Rocm {
            renderer,
            backend_label,
        })
    }

    #[cfg(not(feature = "rocm"))]
    fn new_rocm() -> Result<Self, RunnerError> {
        Err(RunnerError::RocmFeatureDisabled)
    }

    fn label(&self) -> &str {
        match self {
            Self::CpuPreview => BackendPreference::CpuPreview.label(),
            #[cfg(feature = "rocm")]
            Self::Rocm { backend_label, .. } => backend_label,
        }
    }

    fn render_frame(
        &self,
        scene: &Scene,
        sensor: &RgbCameraSensor,
        lidar_config: Option<sim_sensors::LidarConfig>,
        frame_index: u64,
        timestamp_seconds: f64,
    ) -> Result<RenderedFrame, RunnerError> {
        match self {
            Self::CpuPreview => {
                let _ = scene;
                let images = SensorImageSet::synthetic_preview(
                    sensor.intrinsics().width,
                    sensor.intrinsics().height,
                    frame_index,
                );
                let lidar = lidar_config.map(|config| {
                    synthetic_lidar_frame(
                        config,
                        frame_index,
                        FrameMetadata::new(frame_index, timestamp_seconds, "lidar-main"),
                    )
                });
                Ok(RenderedFrame { images, lidar })
            }
            #[cfg(feature = "rocm")]
            Self::Rocm { renderer, .. } => {
                let uploaded = renderer.upload_scene(scene)?;
                let output = renderer.render_uploaded_scene_to_device(
                    &uploaded,
                    sensor,
                    FrameMetadata::new(frame_index, timestamp_seconds, sensor.id()),
                )?;
                let host = renderer.copy_all_to_host(&output)?;
                let images = SensorImageSet::from_frames(host.rgb, host.depth, host.segmentation)?;
                let lidar = if let Some(config) = lidar_config {
                    let output = renderer.render_lidar_uploaded_scene_to_device(
                        &uploaded,
                        config,
                        FrameMetadata::new(frame_index, timestamp_seconds, "lidar-main"),
                    )?;
                    Some(renderer.copy_lidar_to_host(&output)?)
                } else {
                    None
                };
                Ok(RenderedFrame { images, lidar })
            }
        }
    }
}

fn run_project_job(
    project: &LabProject,
    job: &Job,
    index: usize,
    output_dir: PathBuf,
    backend: BackendPreference,
    dataset_outputs: &BTreeMap<String, PathBuf>,
) -> Result<(JobRunReport, Option<PathBuf>), RunnerError> {
    match job {
        Job::RenderOne(render_job) => {
            let run = render_one_for_project(
                project,
                render_job.scenario.clone(),
                output_dir.clone(),
                backend,
                true,
            )?;
            Ok((
                successful_job_report(
                    index,
                    job,
                    output_dir,
                    run.report_path,
                    run.command_report.artifacts,
                ),
                None,
            ))
        }
        Job::Dataset(dataset_job) => {
            let run = generate_dataset_for_project(
                project,
                dataset_job.scenario.clone(),
                dataset_job.frames,
                output_dir.clone(),
                backend,
                true,
            )?;
            let dataset_output = run.report.output_dir.clone();
            Ok((
                successful_job_report(
                    index,
                    job,
                    output_dir,
                    run.report_path,
                    run.command_report.artifacts,
                ),
                Some(dataset_output),
            ))
        }
        Job::Validate(validate_job) => {
            let dataset = validate_job_dataset(project, validate_job, dataset_outputs)?;
            prepare_output_dir(&output_dir, true)?;
            let run = validate_dataset(ValidateDatasetRequest { dataset })?;
            let report = run.report.with_robots(robot_summaries(project)?);
            let report_path = output_dir.join("report.json");
            write_command_report(&report_path, &report)?;
            let artifact = artifact_for("report", &report_path)?;
            Ok((
                successful_job_report(index, job, output_dir, report_path, vec![artifact]),
                None,
            ))
        }
    }
}

fn validate_job_dataset(
    project: &LabProject,
    job: &lab_project::ValidateJob,
    dataset_outputs: &BTreeMap<String, PathBuf>,
) -> Result<PathBuf, RunnerError> {
    if let Some(dataset_job) = &job.dataset_job {
        return dataset_outputs.get(dataset_job).cloned().ok_or_else(|| {
            RunnerError::MissingDatasetJob {
                job: job.name.clone(),
                dataset_job: dataset_job.clone(),
            }
        });
    }
    if let Some(dataset) = &job.dataset {
        return Ok(project.resolve_project_path(dataset));
    }
    Err(RunnerError::MissingValidationDataset {
        job: job.name.clone(),
    })
}

fn successful_job_report(
    index: usize,
    job: &Job,
    output_dir: PathBuf,
    report_path: PathBuf,
    artifacts: Vec<ArtifactSummary>,
) -> JobRunReport {
    JobRunReport {
        index,
        name: job.name().to_string(),
        kind: job.kind().to_string(),
        status: "success".to_string(),
        output_dir,
        report_path,
        artifacts,
        error: None,
    }
}

fn write_project_run_report(
    output_root: &Path,
    project: &LabProject,
    backend: BackendPreference,
    run_id: &str,
    status: ReportStatus,
    robots: Vec<RobotSummary>,
    jobs: Vec<JobRunReport>,
) -> Result<ProjectRunReport, RunnerError> {
    let report = ProjectRunReport {
        project_name: project.name().to_string(),
        backend: backend.label().to_string(),
        run_id: run_id.to_string(),
        output_root: output_root.to_path_buf(),
        status,
        robots,
        jobs,
    };
    let path = output_root.join("run_report.json");
    let json = report.to_json_pretty()?;
    fs::write(&path, json).map_err(|source| RunnerError::Io { path, source })?;
    Ok(report)
}

struct PreviewPlanInput {
    scenario_alias: Option<String>,
    scenario_path: PathBuf,
    sim_repo_path: PathBuf,
    backend: BackendPreference,
    mode: PreviewMode,
    frames: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    dry_run: bool,
    report_root: PathBuf,
    robots: Vec<RobotSummary>,
}

fn build_preview_plan(input: PreviewPlanInput) -> Result<PreviewPlan, RunnerError> {
    let command = if input.backend == BackendPreference::Rocm {
        Some(SimViewerCommand {
            sim_repo_path: input.sim_repo_path.clone(),
            scenario_path: input.scenario_path.clone(),
            mode: input.mode,
            frames: input.frames,
            width: input.width,
            height: input.height,
        })
    } else {
        None
    };
    let report_path = input.frames.map(|_| {
        input
            .report_root
            .join(sanitize_path_segment(
                input
                    .scenario_alias
                    .as_deref()
                    .or_else(|| {
                        input
                            .scenario_path
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                    })
                    .unwrap_or("scenario"),
            ))
            .join(input.mode.label())
            .join("preview_report.json")
    });

    Ok(PreviewPlan {
        scenario_alias: input.scenario_alias,
        scenario_path: input.scenario_path,
        backend: input.backend,
        mode: input.mode,
        frames: input.frames,
        width: input.width,
        height: input.height,
        sim_repo_path: input.sim_repo_path,
        command,
        report_path,
        dry_run: input.dry_run,
        robots: input.robots,
    })
}

fn project_preview_scenario(
    project: &LabProject,
    scenario: Option<String>,
) -> Result<ScenarioRef, RunnerError> {
    if let Some(alias) = scenario {
        return Ok(ScenarioRef::BuiltIn { alias });
    }
    if let Some(alias) = &project.preview.default_scenario {
        return Ok(ScenarioRef::BuiltIn {
            alias: alias.clone(),
        });
    }
    if let Some(alias) = project.default_scenario() {
        return Ok(ScenarioRef::BuiltIn { alias });
    }
    if project.scenarios.len() == 1 {
        return Ok(project.scenarios[0].clone());
    }
    Err(RunnerError::PreviewScenarioRequired {
        available: project
            .scenarios
            .iter()
            .map(|scenario| match scenario {
                ScenarioRef::BuiltIn { alias } => alias.clone(),
                ScenarioRef::Path { path } => path.display().to_string(),
            })
            .collect(),
    })
}

fn select_materialization_robot(
    project: &LabProject,
    requested: Option<&str>,
) -> Result<RobotConfig, RunnerError> {
    let robots = project_robot_configs(project);
    let available = robots
        .iter()
        .map(|robot| robot.name.clone())
        .collect::<Vec<_>>();
    if robots.is_empty() {
        return Err(RunnerError::MaterializationRequiresRobot);
    }
    if let Some(name) = requested {
        return robots
            .into_iter()
            .find(|robot| robot.name == name)
            .cloned()
            .ok_or_else(|| RunnerError::UnknownRobot {
                robot: name.to_string(),
                available,
            });
    }
    if let Some(name) = project.default_robot.as_deref() {
        return robots
            .into_iter()
            .find(|robot| robot.name == name)
            .cloned()
            .ok_or_else(|| RunnerError::UnknownRobot {
                robot: name.to_string(),
                available,
            });
    }
    if robots.len() == 1 {
        return Ok(robots[0].clone());
    }
    Err(RunnerError::MaterializationRobotRequired { available })
}

fn materialization_output_path(
    project: &LabProject,
    out: Option<&PathBuf>,
) -> Result<PathBuf, RunnerError> {
    let output = out
        .cloned()
        .or_else(|| project.materialization.default_output.clone())
        .ok_or(RunnerError::MissingMaterializationOutput)?;
    Ok(absolute_path(project.resolve_project_path(output)))
}

fn materialized_scenario_config(source: &ScenarioConfig, robot: &RobotConfig) -> ScenarioConfig {
    let mut materialized = source.clone();
    materialized.scene_path = normalize_existing_path(absolute_path(materialized.scene_path));
    let rig_base = materialized.rig.base_transform;
    for mount in &mut materialized.rig.mounts {
        mount.transform = robot.sensor_world_transform(rig_base, mount.transform);
    }
    materialized.rig.base_transform = Transform::default();
    materialized
}

fn materialized_sensor_summaries(scenario: &ScenarioConfig) -> Vec<MountedSensorSummary> {
    scenario
        .rig
        .sensor_summary()
        .into_iter()
        .map(|sensor| MountedSensorSummary {
            name: sensor.name,
            sensor_type: sensor.sensor_type,
            mount_transform: sensor.mount_transform,
            world_transform: sensor.world_transform,
        })
        .collect()
}

fn default_materialization_report_path(output_path: &Path) -> PathBuf {
    let stem = output_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("materialized_scenario");
    output_path.with_file_name(format!("{stem}.report.json"))
}

fn write_materialized_scenario(path: &Path, scenario: &ScenarioConfig) -> Result<(), RunnerError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| RunnerError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_string_pretty(scenario).map_err(lab_report::ReportError::from)?;
    fs::write(path, json).map_err(|source| RunnerError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn write_materialization_report(
    path: &Path,
    report: &MaterializationReport,
) -> Result<(), RunnerError> {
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

fn ensure_sim_viewer_available(sim_repo_path: &Path) -> Result<(), RunnerError> {
    let manifest = sim_repo_path.join("apps/sim_viewer/Cargo.toml");
    if manifest.exists() {
        Ok(())
    } else {
        Err(RunnerError::SimViewerUnavailable {
            path: sim_repo_path.to_path_buf(),
        })
    }
}

fn write_preview_report(
    plan: &PreviewPlan,
    exit_status: Option<String>,
) -> Result<PathBuf, RunnerError> {
    let Some(path) = &plan.report_path else {
        return Ok(PathBuf::new());
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| RunnerError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let report = PreviewReport {
        scenario_alias: plan.scenario_alias.clone(),
        scenario_path: plan.scenario_path.clone(),
        backend: plan.backend.label().to_string(),
        mode: plan.mode.label().to_string(),
        frames: plan.frames,
        width: plan.width,
        height: plan.height,
        command: plan.command.as_ref().map(SimViewerCommand::display_command),
        exit_status,
        robots: plan.robots.clone(),
    };
    let json = serde_json::to_string_pretty(&report).map_err(lab_report::ReportError::from)?;
    fs::write(path, json).map_err(|source| RunnerError::Io {
        path: path.clone(),
        source,
    })?;
    Ok(path.clone())
}

fn exit_status_label(status: ExitStatus) -> String {
    status
        .code()
        .map(|code| code.to_string())
        .unwrap_or_else(|| "terminated by signal".to_string())
}

fn project_backend(
    project: &LabProject,
    override_backend: Option<BackendPreference>,
) -> BackendPreference {
    override_backend.unwrap_or_else(|| project.runtime.backend.into())
}

fn ensure_backend_compiled(backend: BackendPreference) -> Result<(), RunnerError> {
    if backend == BackendPreference::Rocm && !cfg!(feature = "rocm") {
        return Err(RunnerError::RocmFeatureDisabled);
    }
    Ok(())
}

fn default_run_id() -> String {
    "latest".to_string()
}

fn project_run_root(project: &LabProject, run_id: &str) -> PathBuf {
    absolute_path(
        project
            .output_root()
            .join(sanitize_path_segment(project.name()))
            .join(sanitize_path_segment(run_id)),
    )
}

fn project_job_output_dir(output_root: &Path, index: usize, kind: &str) -> PathBuf {
    output_root
        .join("jobs")
        .join(format!("{index:03}_{}", sanitize_path_segment(kind)))
}

fn absolute_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn normalize_existing_path(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

fn materialization_output_check(output: &Path) -> DoctorCheck {
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let existing_parent = parent
        .ancestors()
        .find(|candidate| candidate.exists())
        .unwrap_or_else(|| Path::new("."));
    match fs::metadata(existing_parent) {
        Ok(metadata) if metadata.permissions().readonly() => DoctorCheck::warn(
            "materialization output",
            format!(
                "planned output {}; nearest existing parent {} is read-only",
                output.display(),
                existing_parent.display()
            ),
        ),
        Ok(_) => DoctorCheck::ok(
            "materialization output",
            format!(
                "planned output {}; nearest existing parent {} is writable-looking",
                output.display(),
                existing_parent.display()
            ),
        ),
        Err(err) => DoctorCheck::warn(
            "materialization output",
            format!(
                "planned output {}; could not inspect {}: {err}",
                output.display(),
                existing_parent.display()
            ),
        ),
    }
}

fn job_scenario(job: &Job) -> Option<ScenarioRef> {
    match job {
        Job::RenderOne(job) => Some(job.scenario.clone()),
        Job::Dataset(job) => Some(job.scenario.clone()),
        Job::Validate(_) => None,
    }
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

pub fn robot_summaries(project: &LabProject) -> Result<Vec<RobotSummary>, RunnerError> {
    let robots = project_robot_configs(project);
    if robots.is_empty() {
        return Ok(Vec::new());
    }

    let rigs = project_sensor_rigs(project)?;
    let available = rigs.iter().map(|rig| rig.name.clone()).collect::<Vec<_>>();
    robots
        .into_iter()
        .map(|robot| {
            let rig = rigs
                .iter()
                .find(|rig| rig.name == robot.sensor_rig.as_str())
                .ok_or_else(|| RunnerError::MissingRobotSensorRig {
                    robot: robot.name.clone(),
                    sensor_rig: robot.sensor_rig.to_string(),
                    available: available.clone(),
                })?;
            Ok(robot_summary_from_rig(robot, rig))
        })
        .collect()
}

pub fn inspect_robot(project: &LabProject, name: &str) -> Result<RobotSummary, RunnerError> {
    let summaries = robot_summaries(project)?;
    summaries
        .into_iter()
        .find(|robot| robot.name == name)
        .ok_or_else(|| RunnerError::UnknownRobot {
            robot: name.to_string(),
            available: project_robot_configs(project)
                .into_iter()
                .map(|robot| robot.name.clone())
                .collect(),
        })
}

fn project_robot_configs(project: &LabProject) -> Vec<&RobotConfig> {
    project.robot.iter().chain(project.robots.iter()).collect()
}

#[derive(Debug, Clone)]
struct ProjectSensorRig {
    name: String,
    base_transform: Transform,
    mounted_sensors: Vec<MountedSensorSummary>,
}

fn project_sensor_rigs(project: &LabProject) -> Result<Vec<ProjectSensorRig>, RunnerError> {
    let mut rigs = Vec::new();
    for scenario in project_scenario_refs(project) {
        let loaded = load_scenario(project, selection_from_scenario_ref(scenario))?;
        rigs.push(project_sensor_rig_from_sim(&loaded.config.rig));
    }
    Ok(rigs)
}

fn project_sensor_rig_from_sim(rig: &sim_sensors::SensorRig) -> ProjectSensorRig {
    ProjectSensorRig {
        name: rig.name.clone(),
        base_transform: rig.base_transform,
        mounted_sensors: rig
            .sensor_summary()
            .into_iter()
            .map(|sensor| MountedSensorSummary {
                name: sensor.name,
                sensor_type: sensor.sensor_type,
                mount_transform: sensor.mount_transform,
                world_transform: sensor.world_transform,
            })
            .collect(),
    }
}

fn project_scenario_refs(project: &LabProject) -> Vec<ScenarioRef> {
    let mut refs = Vec::new();
    for scenario in &project.scenarios {
        push_unique_scenario_ref(&mut refs, scenario.clone());
    }
    for job in project.ordered_jobs() {
        if let Some(scenario) = job_scenario(&job) {
            push_unique_scenario_ref(&mut refs, scenario);
        }
    }
    if let Some(alias) = &project.preview.default_scenario {
        push_unique_scenario_ref(
            &mut refs,
            ScenarioRef::BuiltIn {
                alias: alias.clone(),
            },
        );
    }
    if let Some(alias) = project.default_scenario() {
        push_unique_scenario_ref(&mut refs, ScenarioRef::BuiltIn { alias });
    }
    refs
}

fn push_unique_scenario_ref(refs: &mut Vec<ScenarioRef>, scenario: ScenarioRef) {
    let key = scenario_ref_key(&scenario);
    if !refs
        .iter()
        .any(|existing| scenario_ref_key(existing) == key)
    {
        refs.push(scenario);
    }
}

fn scenario_ref_key(scenario: &ScenarioRef) -> String {
    match scenario {
        ScenarioRef::BuiltIn { alias } => format!("built_in:{alias}"),
        ScenarioRef::Path { path } => format!("path:{}", path.display()),
    }
}

fn robot_summaries_for_scenario_config(
    project: &LabProject,
    scenario: &sim_datasets::ScenarioConfig,
) -> Result<Vec<RobotSummary>, RunnerError> {
    let robots = project_robot_configs(project);
    if robots.is_empty() {
        return Ok(Vec::new());
    }

    let rig = project_sensor_rig_from_sim(&scenario.rig);
    let available = vec![rig.name.clone()];

    robots
        .into_iter()
        .map(|robot| {
            if robot.sensor_rig.as_str() != rig.name {
                return Err(RunnerError::MissingRobotSensorRig {
                    robot: robot.name.clone(),
                    sensor_rig: robot.sensor_rig.to_string(),
                    available: available.clone(),
                });
            }
            Ok(robot_summary_from_rig(robot, &rig))
        })
        .collect()
}

fn robot_summary_from_rig(robot: &RobotConfig, rig: &ProjectSensorRig) -> RobotSummary {
    let effective_rig_base_transform = robot.base_transform.compose(rig.base_transform);
    let mounted_sensors = rig
        .mounted_sensors
        .iter()
        .map(|sensor| MountedSensorSummary {
            name: sensor.name.clone(),
            sensor_type: sensor.sensor_type.clone(),
            mount_transform: sensor.mount_transform,
            world_transform: robot.base_transform.compose(sensor.world_transform),
        })
        .collect();

    RobotSummary {
        name: robot.name.clone(),
        kind: robot.kind.label().to_string(),
        sensor_rig: robot.sensor_rig.to_string(),
        base_transform: robot.base_transform,
        rig_base_transform: rig.base_transform,
        effective_rig_base_transform,
        body: RobotBodySummary {
            primitive: robot_body_primitive_label(&robot.body.primitive).to_string(),
            object_id: robot.body.object_id,
            material: robot.body.material.clone(),
        },
        mounted_sensors,
    }
}

fn robot_body_primitive_label(primitive: &RobotBodyPrimitive) -> &'static str {
    match primitive {
        RobotBodyPrimitive::None => "none",
        RobotBodyPrimitive::Box { .. } => "box",
        RobotBodyPrimitive::Sphere { .. } => "sphere",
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
        jobs: Vec::new(),
        dataset_jobs: Vec::new(),
        render_jobs: Vec::new(),
        output: lab_project::OutputConfig::default(),
        runtime: lab_project::RuntimeConfig::default(),
        preview: lab_project::PreviewConfig::default(),
        robot: None,
        robots: Vec::new(),
        default_robot: None,
        materialization: lab_project::MaterializationConfig::default(),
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
