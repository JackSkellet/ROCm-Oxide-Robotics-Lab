//! Project/session configuration for rocm-oxide-robotics-lab.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown scenario `{selector}`")]
    UnknownScenario { selector: String },
    #[error("project config has no default_scenario")]
    MissingDefaultScenario,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabProject {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub scenarios: Vec<ScenarioRef>,
    #[serde(default)]
    pub dataset_jobs: Vec<DatasetJob>,
    #[serde(default)]
    pub render_jobs: Vec<RenderJob>,
    #[serde(default)]
    pub output: OutputConfig,
    #[serde(default)]
    pub runtime: RuntimeConfig,
}

impl LabProject {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let path = path.as_ref();
        let json = fs::read_to_string(path)?;
        let raw: RawProject = serde_json::from_str(&json)?;
        let mut project = raw.project;
        project.output.root = raw.output_root;
        register_metadata(
            &project.name,
            ProjectMetadata {
                root: path.parent().map(Path::to_path_buf),
                sim_workspace: raw.sim_workspace,
                default_scenario: raw.default_scenario,
                scenario_catalog: raw.scenario_catalog,
            },
        );
        Ok(project)
    }

    pub fn project_root(&self) -> Option<PathBuf> {
        metadata_for(&self.name).and_then(|metadata| metadata.root)
    }

    pub fn root(&self) -> PathBuf {
        self.project_root_or_current()
    }

    pub fn set_project_root(&mut self, root: impl Into<PathBuf>) {
        let mut metadata = metadata_for(&self.name).unwrap_or_default();
        metadata.root = Some(root.into());
        register_metadata(&self.name, metadata);
    }

    pub fn project_root_or_current(&self) -> PathBuf {
        self.project_root()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn resolve_project_path(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.project_root_or_current().join(path)
        }
    }

    pub fn sim_workspace_path(&self) -> PathBuf {
        let sim_workspace = metadata_for(&self.name)
            .map(|metadata| metadata.sim_workspace)
            .unwrap_or_else(default_sim_workspace);
        self.resolve_project_path(sim_workspace)
    }

    pub fn output_root(&self) -> PathBuf {
        self.resolve_project_path(&self.output.root)
    }

    pub fn default_scenario(&self) -> Option<String> {
        metadata_for(&self.name).and_then(|metadata| metadata.default_scenario)
    }

    pub fn default_scenario_alias(&self) -> Option<&str> {
        metadata_store()
            .lock()
            .expect("project metadata mutex poisoned")
            .get(&self.name)
            .and_then(|metadata| metadata.default_scenario.as_deref())
            .map(|alias| {
                let leaked: &'static str = Box::leak(alias.to_string().into_boxed_str());
                leaked as &str
            })
    }

    pub fn scenario_catalog_entry(&self, alias: &str) -> Option<ScenarioCatalogEntry> {
        metadata_for(&self.name).and_then(|metadata| metadata.scenario_catalog.get(alias).cloned())
    }

    pub fn resolve_default_scenario_path(&self) -> Result<PathBuf, ProjectError> {
        let alias = self
            .default_scenario()
            .ok_or(ProjectError::MissingDefaultScenario)?;
        self.resolve_scenario_path(&alias)
    }

    pub fn resolve_scenario_path(&self, selector: &str) -> Result<PathBuf, ProjectError> {
        if let Some(entry) = self.scenario_catalog_entry(selector) {
            return Ok(self.resolve_project_path(entry.path));
        }
        if looks_like_explicit_path(selector) {
            return Ok(self.resolve_project_path(selector));
        }
        Err(ProjectError::UnknownScenario {
            selector: selector.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioRef {
    BuiltIn { alias: String },
    Path { path: PathBuf },
}

impl ScenarioRef {
    pub fn built_in(alias: impl Into<String>) -> Self {
        Self::BuiltIn {
            alias: alias.into(),
        }
    }

    pub fn path(path: impl Into<PathBuf>) -> Self {
        Self::Path { path: path.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioCatalogEntry {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetJob {
    pub name: String,
    pub scenario: ScenarioRef,
    #[serde(default = "default_dataset_frames")]
    pub frames: u32,
    pub out: PathBuf,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderJob {
    pub name: String,
    pub scenario: ScenarioRef,
    pub out: PathBuf,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputConfig {
    #[serde(default = "default_output_root")]
    pub root: PathBuf,
    #[serde(default)]
    pub overwrite: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            root: default_output_root(),
            overwrite: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RuntimeConfig {
    #[serde(default)]
    pub use_rocm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deterministic_seed: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawProject {
    #[serde(flatten)]
    project: LabProject,
    #[serde(default = "default_sim_workspace")]
    sim_workspace: PathBuf,
    #[serde(default = "default_output_root")]
    output_root: PathBuf,
    #[serde(default)]
    default_scenario: Option<String>,
    #[serde(default)]
    scenario_catalog: BTreeMap<String, ScenarioCatalogEntry>,
}

#[derive(Debug, Clone)]
struct ProjectMetadata {
    root: Option<PathBuf>,
    sim_workspace: PathBuf,
    default_scenario: Option<String>,
    scenario_catalog: BTreeMap<String, ScenarioCatalogEntry>,
}

impl Default for ProjectMetadata {
    fn default() -> Self {
        Self {
            root: None,
            sim_workspace: default_sim_workspace(),
            default_scenario: None,
            scenario_catalog: BTreeMap::new(),
        }
    }
}

static PROJECT_METADATA: OnceLock<Mutex<BTreeMap<String, ProjectMetadata>>> = OnceLock::new();

fn metadata_store() -> &'static Mutex<BTreeMap<String, ProjectMetadata>> {
    PROJECT_METADATA.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn register_metadata(name: &str, metadata: ProjectMetadata) {
    metadata_store()
        .lock()
        .expect("project metadata mutex poisoned")
        .insert(name.to_string(), metadata);
}

fn metadata_for(name: &str) -> Option<ProjectMetadata> {
    metadata_store()
        .lock()
        .expect("project metadata mutex poisoned")
        .get(name)
        .cloned()
}

fn default_output_root() -> PathBuf {
    PathBuf::from("target/robotics_lab")
}

fn default_sim_workspace() -> PathBuf {
    PathBuf::from("../ROCm-Oxide-Sim")
}

fn default_dataset_frames() -> u32 {
    8
}

fn looks_like_explicit_path(selector: &str) -> bool {
    selector.contains('/')
        || selector.contains('\\')
        || selector.ends_with(".json")
        || selector.starts_with('.')
}
