use std::{fs, path::PathBuf};

use lab_project::{LabProject, RuntimeBackend};
use lab_runner::{
    BackendPreference, DatasetRequest, MaterializeScenarioRequest, ProjectDryRunRequest,
    ProjectRunRequest, RunnerConfig, RunnerError, dry_run_project, generate_dataset,
    materialize_scenario, robot_summaries, run_project,
};
use sim_core::{Transform, Vec3};
use sim_datasets::ScenarioConfig;

fn lab_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn project_path() -> PathBuf {
    lab_root().join("examples/projects/basic_lab_project.json")
}

fn robot_project_path() -> PathBuf {
    lab_root().join("examples/projects/robot_sensor_project.json")
}

#[test]
fn dry_run_project_lists_jobs_outputs_and_backend() {
    let project = LabProject::load(project_path()).unwrap();
    let plan = dry_run_project(ProjectDryRunRequest {
        project,
        backend_override: None,
        run_id: Some("test_run".to_string()),
        overwrite: false,
    })
    .unwrap();

    assert_eq!(plan.project_name, "basic_robotics_lab_project");
    assert_eq!(plan.backend, BackendPreference::CpuPreview);
    assert!(plan.robots.is_empty());
    assert_eq!(plan.jobs.len(), 3);
    assert_eq!(plan.jobs[0].index, 0);
    assert_eq!(plan.jobs[0].kind, "render_one");
    assert!(plan.jobs[0].output_dir.ends_with("jobs/000_render_one"));
    assert_eq!(plan.jobs[1].kind, "dataset");
    assert_eq!(plan.jobs[2].kind, "validate");
}

#[test]
fn robot_summaries_compose_robot_base_rig_base_and_mount_transforms() {
    let project = LabProject::load(robot_project_path()).unwrap();

    let summaries = robot_summaries(&project).unwrap();
    let robot = summaries
        .iter()
        .find(|robot| robot.name == "demo_rover")
        .unwrap();
    let lidar = robot
        .mounted_sensors
        .iter()
        .find(|sensor| sensor.name == "roof_lidar")
        .unwrap();

    assert_eq!(robot.kind, "mobile_base");
    assert_eq!(robot.sensor_rig, "front_rig");
    assert_eq!(
        robot.effective_rig_base_transform.translation,
        Vec3::new(1.0, 1.1, 4.5)
    );
    assert_eq!(lidar.world_transform.translation, Vec3::new(1.0, 1.45, 4.5));
}

#[test]
fn missing_robot_sensor_rig_reference_is_reported() {
    let json = r#"{
      "name": "bad_robot_project",
      "sim_workspace": "../../../ROCm-Oxide-Sim",
      "scenarios": [
        { "kind": "built_in", "alias": "basic_sensor_rig" }
      ],
      "robots": [
        {
          "name": "demo_rover",
          "kind": "mobile_base",
          "base_transform": {
            "translation": { "x": 0.0, "y": 0.0, "z": 0.0 },
            "rotation": { "roll": 0.0, "pitch": 0.0, "yaw": 0.0 },
            "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
          },
          "body": { "primitive": { "kind": "none" } },
          "sensor_rig": "missing_rig"
        }
      ]
    }"#;
    let mut project: LabProject = serde_json::from_str(json).unwrap();
    project.set_project_root(lab_root());

    let err = robot_summaries(&project).unwrap_err();

    assert!(matches!(
        err,
        RunnerError::MissingRobotSensorRig { robot, sensor_rig, .. }
            if robot == "demo_rover" && sensor_rig == "missing_rig"
    ));
}

#[test]
fn materialization_writes_rocm_oxide_sim_scenario_with_composed_sensor_transforms() {
    let temp = tempfile::tempdir().unwrap();
    let project = LabProject::load(robot_project_path()).unwrap();
    let out = temp.path().join("materialized_scenario.json");

    let run = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: robot_project_path(),
        scenario: None,
        robot: None,
        out: Some(out.clone()),
        overwrite: true,
        dry_run: false,
        metadata_out: None,
    })
    .unwrap();

    assert_eq!(run.robot_name, "demo_rover");
    assert_eq!(run.rig_name, "front_rig");
    assert_eq!(run.sensor_count, 2);
    assert_eq!(run.output_path, out);
    assert!(run.report_path.as_ref().unwrap().exists());

    let json = fs::read_to_string(&run.output_path).unwrap();
    let scenario: ScenarioConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(scenario.rig.name, "front_rig");
    assert!(scenario.scene_path.is_absolute());
    assert!(scenario.scene_path.exists());
    assert_eq!(scenario.rig.base_transform, Transform::default());

    let front_camera = scenario
        .rig
        .mounts
        .iter()
        .find(|mount| mount.name == "front_camera")
        .unwrap();
    let roof_lidar = scenario
        .rig
        .mounts
        .iter()
        .find(|mount| mount.name == "roof_lidar")
        .unwrap();

    assert_eq!(front_camera.transform.translation, Vec3::new(1.0, 1.1, 4.5));
    assert_eq!(roof_lidar.transform.translation, Vec3::new(1.0, 1.45, 4.5));

    let report_json = fs::read_to_string(run.report_path.unwrap()).unwrap();
    assert!(report_json.contains("\"robot\": \"demo_rover\""));
    assert!(report_json.contains("\"rig\": \"front_rig\""));
    assert!(report_json.contains("front_camera"));
}

#[test]
fn materialization_dry_run_does_not_write_output_or_report() {
    let temp = tempfile::tempdir().unwrap();
    let project = LabProject::load(robot_project_path()).unwrap();
    let out = temp.path().join("dry_run_scenario.json");

    let run = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: robot_project_path(),
        scenario: None,
        robot: None,
        out: Some(out.clone()),
        overwrite: false,
        dry_run: true,
        metadata_out: None,
    })
    .unwrap();

    assert!(run.dry_run);
    assert_eq!(run.output_path, out);
    assert!(run.report_path.is_none());
    assert!(!run.output_path.exists());
}

#[test]
fn materialization_refuses_to_overwrite_without_flag() {
    let temp = tempfile::tempdir().unwrap();
    let project = LabProject::load(robot_project_path()).unwrap();
    let out = temp.path().join("materialized_scenario.json");
    fs::write(&out, "{}").unwrap();

    let err = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: robot_project_path(),
        scenario: None,
        robot: None,
        out: Some(out.clone()),
        overwrite: false,
        dry_run: false,
        metadata_out: None,
    })
    .unwrap_err();

    assert!(matches!(err, RunnerError::OutputFileExists(path) if path == out));
}

#[test]
fn materialization_uses_project_default_robot() {
    let temp = tempfile::tempdir().unwrap();
    let project = LabProject::load(robot_project_path()).unwrap();

    let run = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: robot_project_path(),
        scenario: None,
        robot: None,
        out: Some(temp.path().join("default_robot_scenario.json")),
        overwrite: true,
        dry_run: false,
        metadata_out: None,
    })
    .unwrap();

    assert_eq!(run.robot_name, "demo_rover");
}

#[test]
fn materialization_requires_robot_choice_for_multiple_robots_without_default() {
    let temp = tempfile::tempdir().unwrap();
    let json = r#"{
      "name": "two_robot_project",
      "sim_workspace": "../ROCm-Oxide-Sim",
      "default_scenario": "basic_sensor_rig",
      "scenarios": [
        { "kind": "built_in", "alias": "basic_sensor_rig" }
      ],
      "scenario_catalog": {
        "basic_sensor_rig": {
          "path": "../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json"
        }
      },
      "robots": [
        { "name": "alpha", "kind": "mobile_base", "sensor_rig": "front_rig" },
        { "name": "beta", "kind": "mobile_base", "sensor_rig": "front_rig" }
      ]
    }"#;
    let mut project: LabProject = serde_json::from_str(json).unwrap();
    project.set_project_root(lab_root());

    let err = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: temp.path().join("two_robot_project.json"),
        scenario: None,
        robot: None,
        out: Some(temp.path().join("materialized_scenario.json")),
        overwrite: false,
        dry_run: true,
        metadata_out: None,
    })
    .unwrap_err();

    assert!(matches!(
        err,
        RunnerError::MaterializationRobotRequired { available } if available == vec!["alpha", "beta"]
    ));
}

#[test]
fn materialization_reports_missing_robot() {
    let temp = tempfile::tempdir().unwrap();
    let project = LabProject::load(robot_project_path()).unwrap();

    let err = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: robot_project_path(),
        scenario: None,
        robot: Some("missing_rover".to_string()),
        out: Some(temp.path().join("missing_robot_scenario.json")),
        overwrite: false,
        dry_run: true,
        metadata_out: None,
    })
    .unwrap_err();

    assert!(matches!(
        err,
        RunnerError::UnknownRobot { robot, .. } if robot == "missing_rover"
    ));
}

#[test]
fn materialization_reports_missing_robot_sensor_rig_reference() {
    let temp = tempfile::tempdir().unwrap();
    let json = r#"{
      "name": "bad_materialization_project",
      "sim_workspace": "../ROCm-Oxide-Sim",
      "default_scenario": "basic_sensor_rig",
      "scenarios": [
        { "kind": "built_in", "alias": "basic_sensor_rig" }
      ],
      "scenario_catalog": {
        "basic_sensor_rig": {
          "path": "../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json"
        }
      },
      "robots": [
        { "name": "demo_rover", "kind": "mobile_base", "sensor_rig": "missing_rig" }
      ]
    }"#;
    let mut project: LabProject = serde_json::from_str(json).unwrap();
    project.set_project_root(lab_root());

    let err = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: temp.path().join("bad_materialization_project.json"),
        scenario: None,
        robot: None,
        out: Some(temp.path().join("bad_materialized_scenario.json")),
        overwrite: false,
        dry_run: true,
        metadata_out: None,
    })
    .unwrap_err();

    assert!(matches!(
        err,
        RunnerError::MissingRobotSensorRig { robot, sensor_rig, .. }
            if robot == "demo_rover" && sensor_rig == "missing_rig"
    ));
}

#[test]
fn project_run_writes_summary_and_job_reports() {
    let temp = tempfile::tempdir().unwrap();
    let mut project = LabProject::load(project_path()).unwrap();
    project.output.root = temp.path().join("lab_runs");

    let report = run_project(ProjectRunRequest {
        project,
        backend_override: Some(BackendPreference::CpuPreview),
        run_id: Some("test_run".to_string()),
        overwrite: true,
        continue_on_error: false,
    })
    .unwrap();

    assert_eq!(report.project_name, "basic_robotics_lab_project");
    assert_eq!(report.backend, "cpu-preview");
    assert!(report.robots.is_empty());
    assert_eq!(report.jobs.len(), 3);
    assert!(report.output_root.join("run_report.json").exists());
    assert!(
        report
            .output_root
            .join("jobs/000_render_one/report.json")
            .exists()
    );
    assert!(
        report
            .output_root
            .join("jobs/001_dataset/dataset_manifest.json")
            .exists()
    );
    assert!(
        report
            .output_root
            .join("jobs/002_validate/report.json")
            .exists()
    );
    assert!(report.jobs.iter().all(|job| job.status == "success"));

    let render_report =
        std::fs::read_to_string(report.output_root.join("jobs/000_render_one/report.json"))
            .unwrap();
    assert!(!render_report.contains("\"robots\""));
}

#[test]
fn project_run_report_includes_robot_summary() {
    let temp = tempfile::tempdir().unwrap();
    let mut project = LabProject::load(robot_project_path()).unwrap();
    project.output.root = temp.path().join("lab_runs");

    let report = run_project(ProjectRunRequest {
        project,
        backend_override: Some(BackendPreference::CpuPreview),
        run_id: Some("robot_run".to_string()),
        overwrite: true,
        continue_on_error: false,
    })
    .unwrap();

    assert_eq!(report.robots.len(), 1);
    assert_eq!(report.robots[0].name, "demo_rover");
    assert_eq!(report.robots[0].mounted_sensors.len(), 2);

    let json = std::fs::read_to_string(report.output_root.join("run_report.json")).unwrap();
    assert!(json.contains("\"robots\""));
    assert!(json.contains("demo_rover"));
    assert!(json.contains("front_camera"));
}

#[test]
fn dry_run_normalizes_relative_output_root() {
    let mut project = LabProject::load(project_path()).unwrap();
    project.output.root = PathBuf::from("target/lab_runs");

    let plan = dry_run_project(ProjectDryRunRequest {
        project,
        backend_override: Some(BackendPreference::CpuPreview),
        run_id: Some("relative_path_regression".to_string()),
        overwrite: false,
    })
    .unwrap();

    assert!(plan.output_root.is_absolute());
    assert!(plan.jobs.iter().all(|job| job.output_dir.is_absolute()));
}

#[test]
fn rocm_backend_is_rejected_without_rocm_feature() {
    if cfg!(feature = "rocm") {
        return;
    }

    let err = generate_dataset(DatasetRequest {
        config: RunnerConfig {
            lab_root: lab_root(),
        },
        scenario: lab_project::ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        frames: 1,
        out: tempfile::tempdir().unwrap().path().join("dataset"),
        backend: BackendPreference::Rocm,
        overwrite: true,
    })
    .unwrap_err();

    assert!(matches!(err, RunnerError::RocmFeatureDisabled));
}

#[test]
fn runtime_backend_deserializes_from_kebab_case() {
    let backend: RuntimeBackend = serde_json::from_str("\"cpu-preview\"").unwrap();
    assert_eq!(backend, RuntimeBackend::CpuPreview);
    let backend: RuntimeBackend = serde_json::from_str("\"rocm\"").unwrap();
    assert_eq!(backend, RuntimeBackend::Rocm);
}
