//! Reports for ROCm-Oxide Robotics Lab runs.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sim_core::Transform;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("failed to serialize report: {0}")]
    Serialize(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    Success,
    Warning,
    Failed,
}

impl ReportStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetSummary {
    pub path: PathBuf,
    pub frame_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSummary {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}

impl ArtifactSummary {
    pub fn new(name: impl Into<String>, path: PathBuf, bytes: u64) -> Self {
        Self {
            name: name.into(),
            path,
            bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobotBodySummary {
    pub primitive: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MountedSensorSummary {
    pub name: String,
    pub sensor_type: String,
    pub mount_transform: Transform,
    pub world_transform: Transform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobotSummary {
    pub name: String,
    pub kind: String,
    pub sensor_rig: String,
    pub base_transform: Transform,
    pub rig_base_transform: Transform,
    pub effective_rig_base_transform: Transform,
    pub body: RobotBodySummary,
    #[serde(default)]
    pub mounted_sensors: Vec<MountedSensorSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRunReport {
    pub index: usize,
    pub name: String,
    pub kind: String,
    pub status: String,
    pub output_dir: PathBuf,
    pub report_path: PathBuf,
    #[serde(default)]
    pub artifacts: Vec<ArtifactSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectRunReport {
    pub project_name: String,
    pub backend: String,
    pub run_id: String,
    pub output_root: PathBuf,
    pub status: ReportStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
    #[serde(default)]
    pub jobs: Vec<JobRunReport>,
}

impl ProjectRunReport {
    pub fn to_json_pretty(&self) -> Result<String, ReportError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterializationReport {
    pub source_project: PathBuf,
    pub source_scenario: ScenarioSummary,
    pub robot: String,
    pub rig: String,
    pub output_scenario_path: PathBuf,
    pub overwrite: bool,
    pub dry_run: bool,
    #[serde(default)]
    pub sensors: Vec<MountedSensorSummary>,
    #[serde(default)]
    pub messages: Vec<String>,
}

impl MaterializationReport {
    pub fn to_json_pretty(&self) -> Result<String, ReportError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    pub command: String,
    pub status: ReportStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<ScenarioSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dataset: Option<DatasetSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robot: Option<RobotSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<RobotSummary>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactSummary>,
    #[serde(default)]
    pub messages: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl RunReport {
    pub fn new(command: impl Into<String>, status: ReportStatus) -> Self {
        Self {
            command: command.into(),
            status,
            scenario: None,
            dataset: None,
            robot: None,
            robots: Vec::new(),
            artifacts: Vec::new(),
            messages: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn with_scenario(mut self, scenario: ScenarioSummary) -> Self {
        self.scenario = Some(scenario);
        self
    }

    pub fn with_dataset(mut self, dataset: DatasetSummary) -> Self {
        self.dataset = Some(dataset);
        self
    }

    pub fn with_robot(mut self, robot: RobotSummary) -> Self {
        self.robot = Some(robot.clone());
        self.robots.push(robot);
        self
    }

    pub fn with_robots(mut self, robots: Vec<RobotSummary>) -> Self {
        self.robot = robots.first().cloned();
        self.robots = robots;
        self
    }

    pub fn with_artifact(mut self, artifact: ArtifactSummary) -> Self {
        self.artifacts.push(artifact);
        self
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.messages.push(message.into());
        self
    }

    pub fn with_warning(mut self, warning: impl Into<String>) -> Self {
        self.warnings.push(warning.into());
        self
    }

    pub fn to_json_pretty(&self) -> Result<String, ReportError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn to_text(&self) -> String {
        let mut text = String::new();
        text.push_str(&format!("{}: {}\n", self.command, self.status.as_str()));
        if let Some(scenario) = &self.scenario {
            if let Some(name) = &scenario.name {
                text.push_str(&format!("scenario: {name}\n"));
            }
            text.push_str(&format!("scenario_path: {}\n", scenario.path.display()));
        }
        if let Some(dataset) = &self.dataset {
            text.push_str(&format!("dataset: {}\n", dataset.path.display()));
            text.push_str(&format!("frames: {}\n", dataset.frame_count));
            if let Some(manifest) = &dataset.manifest_path {
                text.push_str(&format!("manifest: {}\n", manifest.display()));
            }
        }
        for robot in &self.robots {
            text.push_str(&format!("robot: {}\n", robot.name));
            text.push_str(&format!("sensor_rig: {}\n", robot.sensor_rig));
            for sensor in &robot.mounted_sensors {
                text.push_str(&format!(
                    "mounted_sensor: {} {}\n",
                    sensor.name, sensor.sensor_type
                ));
            }
        }
        for artifact in &self.artifacts {
            text.push_str(&format!(
                "artifact: {} {} ({} bytes)\n",
                artifact.name,
                artifact.path.display(),
                artifact.bytes
            ));
        }
        for message in &self.messages {
            text.push_str(&format!("message: {message}\n"));
        }
        for warning in &self.warnings {
            text.push_str(&format!("warning: {warning}\n"));
        }
        text
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ReportInput<R = Value, S = Value> {
    pub run: Option<R>,
    pub scenario: Option<S>,
    pub component_statuses: Vec<(String, String)>,
}

pub fn render_markdown_report<R, S>(input: ReportInput<R, S>) -> String
where
    R: Serialize,
    S: Serialize,
{
    let mut report = String::from("# ROCm-Oxide Robotics Lab Report\n\n");

    if let Some(scenario) = input.scenario {
        let value = serde_json::to_value(scenario).unwrap_or(Value::Null);
        report.push_str("## Scenario\n\n");
        push_field(&mut report, "name", value_str(&value, "name"));
        push_field(&mut report, "rig", value_str(&value, "rig_name"));
        if let (Some(sensor_count), Some(camera_count), Some(lidar_count)) = (
            value_u64(&value, "sensor_count"),
            value_u64(&value, "camera_count"),
            value_u64(&value, "lidar_count"),
        ) {
            report.push_str(&format!(
                "- sensors: {sensor_count} total, {camera_count} camera, {lidar_count} lidar\n"
            ));
        }
        if let (Some(frame_count), Some(width), Some(height)) = (
            value_u64(&value, "frame_count"),
            value_u64(&value, "width"),
            value_u64(&value, "height"),
        ) {
            report.push_str(&format!(
                "- dataset: {frame_count} frames at {width}x{height}\n"
            ));
        }
        push_field(&mut report, "scenario path", value_str(&value, "path"));
        push_field(&mut report, "scene path", value_str(&value, "scene_path"));
        report.push('\n');
    }

    if let Some(run) = input.run {
        let value = serde_json::to_value(run).unwrap_or(Value::Null);
        report.push_str("## Run\n\n");
        push_field(&mut report, "project", value_str(&value, "project_name"));
        push_field(&mut report, "scenario", value_str(&value, "scenario_name"));
        push_field(&mut report, "backend", value_str(&value, "backend_label"));
        if let Some(robots) = value.get("robots").and_then(Value::as_array) {
            for robot in robots {
                push_field(&mut report, "robot", value_str(robot, "name"));
                push_field(&mut report, "sensor rig", value_str(robot, "sensor_rig"));
            }
        } else if let Some(robot) = value.get("robot") {
            push_field(&mut report, "robot", value_str(robot, "name"));
            push_field(&mut report, "sensor rig", value_str(robot, "sensor_rig"));
        }
        if let Some(frame_count) = value_u64(&value, "frame_count") {
            report.push_str(&format!("- frames: {frame_count}\n"));
        }
        push_field(&mut report, "output", value_str(&value, "output_dir"));
        push_field(&mut report, "manifest", value_str(&value, "manifest_path"));
        report.push('\n');
    }

    if !input.component_statuses.is_empty() {
        report.push_str("## Components\n\n");
        for (component, status) in input.component_statuses {
            report.push_str(&format!("- {component}: {status}\n"));
        }
    }

    report
}

fn push_field(report: &mut String, label: &str, value: Option<&str>) {
    if let Some(value) = value {
        report.push_str(&format!("- {label}: {value}\n"));
    }
}

fn value_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn value_u64(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(Value::as_u64)
}
