//! Scenario catalog and reference resolution.

use lab_project::{LabProject, ScenarioRef};
use serde::{Deserialize, Serialize};
use sim_datasets::ScenarioConfig;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScenarioCatalogError {
    #[error("unknown built-in scenario alias `{alias}`")]
    UnknownAlias { alias: String },
    #[error("scenario file does not exist: {path}")]
    MissingScenarioPath { path: PathBuf },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type ScenarioError = ScenarioCatalogError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltInScenario {
    pub alias: &'static str,
    pub path: &'static str,
    pub description: &'static str,
}

const BUILT_INS: &[BuiltInScenario] = &[
    BuiltInScenario {
        alias: "basic_sensor_rig",
        path: "examples/scenarios/basic_sensor_rig.json",
        description: "Static camera and LiDAR rig over the boxes scene.",
    },
    BuiltInScenario {
        alias: "randomized_boxes_rig",
        path: "examples/scenarios/randomized_boxes_rig.json",
        description: "Boxes scene with deterministic domain randomization.",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioCatalog {
    lab_root: PathBuf,
    sim_root: PathBuf,
}

impl ScenarioCatalog {
    pub fn from_lab_root(lab_root: impl Into<PathBuf>) -> Self {
        let lab_root = lab_root.into();
        let sim_root = lab_root.join("../ROCm-Oxide-Sim");
        Self { lab_root, sim_root }
    }

    pub fn built_ins(&self) -> &'static [BuiltInScenario] {
        BUILT_INS
    }

    pub fn resolve_scenario_ref(
        &self,
        scenario: &ScenarioRef,
    ) -> Result<ResolvedScenario, ScenarioCatalogError> {
        match scenario {
            ScenarioRef::BuiltIn { alias } => {
                let built_in =
                    find_builtin(alias).ok_or_else(|| ScenarioCatalogError::UnknownAlias {
                        alias: alias.clone(),
                    })?;
                let path = self.sim_root.join(built_in.path);
                if !path.exists() {
                    return Err(ScenarioCatalogError::MissingScenarioPath { path });
                }
                Ok(ResolvedScenario {
                    alias: Some(alias.clone()),
                    path,
                })
            }
            ScenarioRef::Path { path } => {
                let path = if path.is_absolute() {
                    path.clone()
                } else {
                    self.lab_root.join(path)
                };
                Ok(ResolvedScenario { alias: None, path })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedScenario {
    pub alias: Option<String>,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScenarioSelection {
    Default,
    Alias(String),
    Path(PathBuf),
}

impl ScenarioSelection {
    pub fn from_optional_selector(selector: Option<String>) -> Self {
        selector.map_or(Self::Default, Self::Alias)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedScenario {
    pub alias: Option<String>,
    pub selector: ScenarioSelection,
    pub path: PathBuf,
    pub config: ScenarioConfig,
}

impl LoadedScenario {
    pub fn summary(&self) -> ScenarioSummary {
        let dataset = self.config.dataset_config();
        let camera = self.config.primary_camera().map(|(_, camera)| camera);
        let sensor_count = self.config.rig.mounts.len();
        let camera_count = self
            .config
            .rig
            .mounts
            .iter()
            .filter(|mount| mount.sensor.camera_config().is_some())
            .count();
        let lidar_count = self
            .config
            .rig
            .mounts
            .iter()
            .filter(|mount| mount.sensor.lidar_config().is_some())
            .count();

        ScenarioSummary {
            name: self.config.name.clone(),
            path: self.path.clone(),
            scene_path: self.config.scene_path.clone(),
            rig_name: self.config.rig.name.clone(),
            sensor_count,
            camera_count,
            lidar_count,
            frame_count: dataset.frame_count,
            width: camera.map_or(dataset.width, |camera| camera.width),
            height: camera.map_or(dataset.height, |camera| camera.height),
            domain_randomization: dataset.domain_randomization.enabled,
            lidar_enabled: dataset.lidar.enabled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioSummary {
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
    pub domain_randomization: bool,
    pub lidar_enabled: bool,
}

pub fn load_scenario(
    project: &LabProject,
    selection: ScenarioSelection,
) -> Result<LoadedScenario, ScenarioCatalogError> {
    let resolved = resolve_project_scenario(project, &selection)?;
    load_scenario_path(project, resolved.path, resolved.alias, selection)
}

pub fn load_scenario_path(
    project: &LabProject,
    path: PathBuf,
    alias: Option<String>,
    selector: ScenarioSelection,
) -> Result<LoadedScenario, ScenarioCatalogError> {
    if !path.exists() {
        return Err(ScenarioCatalogError::MissingScenarioPath { path });
    }
    let json = std::fs::read_to_string(&path)?;
    let mut config: ScenarioConfig = serde_json::from_str(&json)?;
    config.scene_path = resolve_scene_path(project, &path, &config.scene_path);
    Ok(LoadedScenario {
        alias,
        selector,
        path,
        config: config.normalized(),
    })
}

pub fn resolve_scene_path(
    project: &LabProject,
    scenario_path: &Path,
    scene_path: &Path,
) -> PathBuf {
    if scene_path.is_absolute() {
        return scene_path.to_path_buf();
    }
    let sim_candidate = project.sim_workspace_path().join(scene_path);
    if sim_candidate.exists() {
        return sim_candidate;
    }
    if let Some(parent) = scenario_path.parent() {
        let scenario_relative = parent.join(scene_path);
        if scenario_relative.exists() {
            return scenario_relative;
        }
    }
    sim_candidate
}

fn resolve_project_scenario(
    project: &LabProject,
    selection: &ScenarioSelection,
) -> Result<ResolvedScenario, ScenarioCatalogError> {
    match selection {
        ScenarioSelection::Default => {
            let alias =
                project
                    .default_scenario()
                    .ok_or_else(|| ScenarioCatalogError::UnknownAlias {
                        alias: "default".to_string(),
                    })?;
            resolve_project_scenario(project, &ScenarioSelection::Alias(alias))
        }
        ScenarioSelection::Path(path) => Ok(ResolvedScenario {
            alias: None,
            path: project.resolve_project_path(path),
        }),
        ScenarioSelection::Alias(alias) => {
            if let Some(entry) = project.scenario_catalog_entry(alias) {
                return Ok(ResolvedScenario {
                    alias: Some(alias.clone()),
                    path: project.resolve_project_path(entry.path),
                });
            }
            let built_in =
                find_builtin(alias).ok_or_else(|| ScenarioCatalogError::UnknownAlias {
                    alias: alias.clone(),
                })?;
            Ok(ResolvedScenario {
                alias: Some(alias.clone()),
                path: project.sim_workspace_path().join(built_in.path),
            })
        }
    }
}

fn find_builtin(alias: &str) -> Option<BuiltInScenario> {
    let normalized = alias.replace('-', "_");
    BUILT_INS
        .iter()
        .copied()
        .find(|scenario| scenario.alias == normalized)
}

pub fn selection_from_scenario_ref(scenario: ScenarioRef) -> ScenarioSelection {
    match scenario {
        ScenarioRef::BuiltIn { alias } => ScenarioSelection::Alias(alias),
        ScenarioRef::Path { path } => ScenarioSelection::Path(path),
    }
}

pub fn scenario_ref_from_cli(alias: Option<String>, path: Option<PathBuf>) -> ScenarioSelection {
    match (alias, path) {
        (_, Some(path)) => ScenarioSelection::Path(path),
        (Some(alias), None) => ScenarioSelection::Alias(alias),
        (None, None) => ScenarioSelection::Default,
    }
}

pub fn sim_root_from_lab_root(lab_root: &Path) -> PathBuf {
    lab_root.join("../ROCm-Oxide-Sim")
}
