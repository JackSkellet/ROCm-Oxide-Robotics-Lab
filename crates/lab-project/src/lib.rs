//! Project/session configuration for rocm-oxide-robotics-lab.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use sim_core::{Transform, Vec3};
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabProject {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub scenarios: Vec<ScenarioRef>,
    #[serde(default)]
    pub jobs: Vec<Job>,
    #[serde(default)]
    pub dataset_jobs: Vec<DatasetJob>,
    #[serde(default)]
    pub render_jobs: Vec<RenderJob>,
    #[serde(default)]
    pub output: OutputConfig,
    #[serde(default)]
    pub runtime: RuntimeConfig,
    #[serde(default)]
    pub preview: PreviewConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot: Option<RobotConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_robot: Option<String>,
    #[serde(default)]
    pub materialization: MaterializationConfig,
}

impl LabProject {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let path = path.as_ref();
        let json = fs::read_to_string(path)?;
        let raw: RawProject = serde_json::from_str(&json)?;
        let mut project = raw.project;
        project.output.root = raw.output_root;
        project.runtime.normalize_backend();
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
        let resolved = self.resolve_project_path(sim_workspace);
        if resolved.exists() {
            return resolved;
        }
        let root = self.project_root_or_current();
        for ancestor in root.ancestors() {
            let candidate = ancestor.join("../ROCm-Oxide-Sim");
            if candidate.exists() {
                return candidate;
            }
        }
        resolved
    }

    pub fn output_root(&self) -> PathBuf {
        self.resolve_project_path(&self.output.root)
    }

    pub fn default_scenario(&self) -> Option<String> {
        metadata_for(&self.name).and_then(|metadata| metadata.default_scenario)
    }

    pub fn default_scenario_alias(&self) -> Option<&str> {
        metadata_for(&self.name)
            .and_then(|metadata| metadata.default_scenario)
            .map(|alias| {
                let leaked: &'static str = Box::leak(alias.into_boxed_str());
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

    pub fn ordered_jobs(&self) -> Vec<Job> {
        if !self.jobs.is_empty() {
            return self.jobs.clone();
        }

        self.render_jobs
            .iter()
            .cloned()
            .map(Job::RenderOne)
            .chain(self.dataset_jobs.iter().cloned().map(Job::Dataset))
            .collect()
    }

    pub fn primary_robot(&self) -> Option<&RobotConfig> {
        self.robot.as_ref().or_else(|| self.robots.first())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MaterializationConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_output: Option<PathBuf>,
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
    #[serde(default)]
    pub out: PathBuf,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderJob {
    pub name: String,
    pub scenario: ScenarioRef,
    #[serde(default)]
    pub out: PathBuf,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateJob {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_job: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    RenderOne(RenderJob),
    Dataset(DatasetJob),
    Validate(ValidateJob),
}

impl Job {
    pub fn name(&self) -> &str {
        match self {
            Self::RenderOne(job) => &job.name,
            Self::Dataset(job) => &job.name,
            Self::Validate(job) => &job.name,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::RenderOne(_) => "render_one",
            Self::Dataset(_) => "dataset",
            Self::Validate(_) => "validate",
        }
    }
}

impl Serialize for Job {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::RenderOne(job) => TaggedJob {
                kind: "render_one",
                fields: job,
            }
            .serialize(serializer),
            Self::Dataset(job) => TaggedJob {
                kind: "dataset",
                fields: job,
            }
            .serialize(serializer),
            Self::Validate(job) => TaggedJob {
                kind: "validate",
                fields: job,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Job {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let mut value = serde_json::Value::deserialize(deserializer)?;
        let object = value
            .as_object_mut()
            .ok_or_else(|| D::Error::custom("project job must be a JSON object"))?;
        let kind = object
            .remove("kind")
            .or_else(|| object.remove("type"))
            .and_then(|value| value.as_str().map(ToOwned::to_owned))
            .ok_or_else(|| D::Error::missing_field("kind"))?;
        let kind = kind.replace('-', "_");
        match kind.as_str() {
            "render_one" => serde_json::from_value(value)
                .map(Self::RenderOne)
                .map_err(D::Error::custom),
            "dataset" => serde_json::from_value(value)
                .map(Self::Dataset)
                .map_err(D::Error::custom),
            "validate" => serde_json::from_value(value)
                .map(Self::Validate)
                .map_err(D::Error::custom),
            _ => Err(D::Error::custom(format!(
                "unknown project job kind `{kind}`"
            ))),
        }
    }
}

#[derive(Serialize)]
struct TaggedJob<'a, T> {
    kind: &'static str,
    #[serde(flatten)]
    fields: &'a T,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeBackend {
    #[default]
    CpuPreview,
    Rocm,
}

impl RuntimeBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::CpuPreview => "cpu-preview",
            Self::Rocm => "rocm",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RuntimeConfig {
    #[serde(default)]
    pub backend: RuntimeBackend,
    #[serde(default)]
    pub cpu_preview_options: CpuPreviewOptions,
    #[serde(default)]
    pub rocm_options: RocmOptions,
    #[serde(default)]
    pub use_rocm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deterministic_seed: Option<u64>,
}

impl RuntimeConfig {
    fn normalize_backend(&mut self) {
        if self.use_rocm && self.backend == RuntimeBackend::CpuPreview {
            self.backend = RuntimeBackend::Rocm;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuPreviewOptions {
    #[serde(default = "default_cpu_preview_deterministic")]
    pub deterministic: bool,
}

impl Default for CpuPreviewOptions {
    fn default() -> Self {
        Self {
            deterministic: default_cpu_preview_deterministic(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RocmOptions {
    #[serde(default = "default_rocm_require_device")]
    pub require_device: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PreviewConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_scenario: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<RuntimeBackend>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobotConfig {
    #[serde(default)]
    pub kind: RobotKind,
    pub name: String,
    #[serde(default)]
    pub body: RobotBodyConfig,
    #[serde(default)]
    pub base_transform: Transform,
    pub sensor_rig: ScenarioRigRef,
}

impl RobotConfig {
    pub fn sensor_world_transform(
        &self,
        rig_base: Transform,
        mount_transform: Transform,
    ) -> Transform {
        self.base_transform
            .compose(rig_base)
            .compose(mount_transform)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RobotKind {
    StaticPlatform,
    MobileBase,
    AerialDrone,
    UnderwaterVehicle,
    Custom(String),
}

impl Default for RobotKind {
    fn default() -> Self {
        Self::StaticPlatform
    }
}

impl RobotKind {
    pub fn label(&self) -> &str {
        match self {
            Self::StaticPlatform => "static_platform",
            Self::MobileBase => "mobile_base",
            Self::AerialDrone => "aerial_drone",
            Self::UnderwaterVehicle => "underwater_vehicle",
            Self::Custom(label) => label.as_str(),
        }
    }
}

impl Serialize for RobotKind {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.label())
    }
}

impl<'de> Deserialize<'de> for RobotKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let label = String::deserialize(deserializer)?;
        Ok(match label.as_str() {
            "placeholder" | "static_platform" => Self::StaticPlatform,
            "mobile_base" => Self::MobileBase,
            "aerial_drone" => Self::AerialDrone,
            "underwater_vehicle" => Self::UnderwaterVehicle,
            _ => Self::Custom(label),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ScenarioRigRef(String);

impl ScenarioRigRef {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ScenarioRigRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<&str> for ScenarioRigRef {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for ScenarioRigRef {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RobotBodyConfig {
    #[serde(default)]
    pub primitive: RobotBodyPrimitive,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RobotBodyPrimitive {
    None,
    Box { half_extents: Vec3 },
    Sphere { radius: f32 },
}

impl Default for RobotBodyPrimitive {
    fn default() -> Self {
        Self::None
    }
}

impl Default for RocmOptions {
    fn default() -> Self {
        Self {
            require_device: default_rocm_require_device(),
        }
    }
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

static PROJECT_METADATA: OnceLock<Mutex<BTreeMap<(String, String), ProjectMetadata>>> =
    OnceLock::new();

fn metadata_store() -> &'static Mutex<BTreeMap<(String, String), ProjectMetadata>> {
    PROJECT_METADATA.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn register_metadata(name: &str, metadata: ProjectMetadata) {
    metadata_store()
        .lock()
        .expect("project metadata mutex poisoned")
        .insert(metadata_key(name), metadata);
}

fn metadata_for(name: &str) -> Option<ProjectMetadata> {
    metadata_store()
        .lock()
        .expect("project metadata mutex poisoned")
        .get(&metadata_key(name))
        .cloned()
}

fn metadata_key(name: &str) -> (String, String) {
    (
        format!("{:?}", std::thread::current().id()),
        name.to_string(),
    )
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

fn default_cpu_preview_deterministic() -> bool {
    true
}

fn default_rocm_require_device() -> bool {
    true
}

fn looks_like_explicit_path(selector: &str) -> bool {
    selector.contains('/')
        || selector.contains('\\')
        || selector.ends_with(".json")
        || selector.starts_with('.')
}
