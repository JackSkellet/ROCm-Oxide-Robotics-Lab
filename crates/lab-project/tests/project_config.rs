use lab_project::{Job, LabProject, ProjectError, RobotBodyPrimitive, RobotKind, RuntimeBackend};
use sim_core::{Transform, Vec3};
use std::{fs, path::Path};

#[test]
fn project_config_resolves_relative_paths_and_catalog_aliases() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("sim")).unwrap();
    fs::create_dir_all(temp.path().join("scenarios")).unwrap();
    let config_path = temp.path().join("lab_project.json");
    fs::write(
        &config_path,
        r#"{
          "name": "Test Robotics Lab",
          "sim_workspace": "sim",
          "output_root": "target/lab-output",
          "default_scenario": "basic",
          "scenario_catalog": {
            "basic": {
              "path": "scenarios/basic_sensor_rig.json",
              "description": "small camera and lidar rig"
            }
          }
        }"#,
    )
    .unwrap();

    let project = LabProject::load(&config_path).unwrap();

    assert_eq!(project.name(), "Test Robotics Lab");
    assert_eq!(project.root(), temp.path());
    assert_eq!(project.sim_workspace_path(), temp.path().join("sim"));
    assert_eq!(project.output_root(), temp.path().join("target/lab-output"));
    assert_eq!(project.default_scenario_alias(), Some("basic"));
    assert_eq!(
        project.resolve_scenario_path("basic").unwrap(),
        temp.path().join("scenarios/basic_sensor_rig.json")
    );
    assert_eq!(
        project
            .resolve_scenario_path("scenarios/explicit_sensor_rig.json")
            .unwrap(),
        temp.path().join("scenarios/explicit_sensor_rig.json")
    );
}

#[test]
fn project_config_parses_optional_robot_metadata() {
    let project: LabProject = serde_json::from_str(
        r#"{
          "name": "Robot Metadata Lab",
          "robot": {
            "name": "mobile_base_placeholder",
            "sensor_rig": "front_rig",
            "base_transform": {
              "translation": { "x": 1.0, "y": 0.5, "z": -2.0 },
              "rotation": { "roll": 0.0, "pitch": 0.0, "yaw": 1.57 },
              "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
            }
          }
        }"#,
    )
    .unwrap();

    let robot = project.robot.as_ref().expect("robot metadata");
    assert_eq!(robot.name, "mobile_base_placeholder");
    assert_eq!(robot.sensor_rig.as_str(), "front_rig");
    assert_eq!(robot.base_transform.translation.z, -2.0);
}

#[test]
fn project_config_parses_materialization_defaults() {
    let project: LabProject = serde_json::from_str(
        r#"{
          "name": "Robot Materialization Lab",
          "default_robot": "demo_rover",
          "materialization": {
            "default_output": "../../target/materialized_scenario.json"
          },
          "robots": [
            { "name": "demo_rover", "kind": "mobile_base", "sensor_rig": "front_rig" }
          ]
        }"#,
    )
    .unwrap();

    assert_eq!(project.default_robot.as_deref(), Some("demo_rover"));
    assert_eq!(
        project.materialization.default_output.as_deref(),
        Some(Path::new("../../target/materialized_scenario.json"))
    );
}

#[test]
fn project_config_parses_runtime_backend_and_ordered_jobs() {
    let json = include_str!("../../../examples/projects/basic_lab_project.json");
    let project: LabProject = serde_json::from_str(json).unwrap();

    assert_eq!(project.runtime.backend, RuntimeBackend::CpuPreview);
    assert_eq!(
        project.preview.default_scenario.as_deref(),
        Some("basic_sensor_rig")
    );
    assert_eq!(project.preview.default_mode.as_deref(), Some("rgb"));
    assert_eq!(project.jobs.len(), 3);
    assert!(matches!(project.jobs[0], Job::RenderOne(_)));
    assert!(matches!(project.jobs[1], Job::Dataset(_)));
    assert!(matches!(project.jobs[2], Job::Validate(_)));
    assert!(project.robot.is_none());
    assert!(project.robots.is_empty());
}

#[test]
fn project_config_parses_robot_placeholder_and_composes_sensor_mounts() {
    let json = r#"{
      "name": "Robot Project",
      "robots": [
        {
          "name": "demo_rover",
          "kind": "mobile_base",
          "base_transform": {
            "translation": { "x": 2.0, "y": 0.0, "z": 1.0 },
            "rotation": { "roll": 0.0, "pitch": 0.0, "yaw": 0.0 },
            "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
          },
          "body": {
            "primitive": {
              "kind": "box",
              "half_extents": { "x": 0.7, "y": 0.25, "z": 0.45 }
            },
            "object_id": 91,
            "material": "matte_gray"
          },
          "sensor_rig": "front_rig"
        }
      ]
    }"#;

    let project: LabProject = serde_json::from_str(json).unwrap();
    let robot = &project.robots[0];

    assert_eq!(robot.name, "demo_rover");
    assert_eq!(robot.kind, RobotKind::MobileBase);
    assert_eq!(robot.sensor_rig.as_str(), "front_rig");
    assert_eq!(robot.body.object_id, Some(91));
    assert_eq!(robot.body.material.as_deref(), Some("matte_gray"));
    assert!(matches!(
        robot.body.primitive,
        RobotBodyPrimitive::Box { half_extents } if half_extents == Vec3::new(0.7, 0.25, 0.45)
    ));

    let rig_base = Transform::from_translation(Vec3::new(0.0, 1.1, 0.0));
    let mount = Transform::from_translation(Vec3::new(0.0, 0.35, -0.2));
    let world = robot.sensor_world_transform(rig_base, mount);

    assert_eq!(world.translation, Vec3::new(2.0, 1.45, 0.8));
}

#[test]
fn robot_kind_accepts_custom_labels_without_rejecting_project_files() {
    let kind: RobotKind = serde_json::from_str(r#""tracked_lab_cart""#).unwrap();

    assert_eq!(kind, RobotKind::Custom("tracked_lab_cart".to_string()));
    assert_eq!(
        serde_json::to_string(&kind).unwrap(),
        r#""tracked_lab_cart""#
    );
}

#[test]
fn project_config_reports_unknown_bare_scenario_alias() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = temp.path().join("lab_project.json");
    fs::write(
        &config_path,
        r#"{
          "name": "Test Robotics Lab",
          "scenario_catalog": {}
        }"#,
    )
    .unwrap();

    let project = LabProject::load(&config_path).unwrap();
    let err = project.resolve_scenario_path("missing").unwrap_err();

    assert!(matches!(
        err,
        ProjectError::UnknownScenario { selector } if selector == "missing"
    ));
}
