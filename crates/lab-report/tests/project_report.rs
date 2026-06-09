use std::path::PathBuf;

use lab_report::{
    ArtifactSummary, JobRunReport, MaterializationReport, MountedSensorSummary, ProjectRunReport,
    ReportStatus, RobotBodySummary, RobotSummary, ScenarioSummary,
};
use sim_core::{Transform, Vec3};

#[test]
fn project_run_report_serializes_backend_jobs_and_artifacts() {
    let report = ProjectRunReport {
        project_name: "basic_robotics_lab_project".to_string(),
        backend: "cpu-preview".to_string(),
        run_id: "test_run".to_string(),
        output_root: PathBuf::from("target/lab_runs/basic/test_run"),
        status: ReportStatus::Success,
        robots: vec![RobotSummary {
            name: "demo_rover".to_string(),
            kind: "mobile_base".to_string(),
            sensor_rig: "front_rig".to_string(),
            base_transform: Transform::from_translation(Vec3::new(1.0, 0.0, 0.0)),
            rig_base_transform: Transform::from_translation(Vec3::new(0.0, 1.1, 4.5)),
            effective_rig_base_transform: Transform::from_translation(Vec3::new(1.0, 1.1, 4.5)),
            body: RobotBodySummary {
                primitive: "box".to_string(),
                object_id: Some(91),
                material: Some("matte_gray".to_string()),
            },
            mounted_sensors: vec![MountedSensorSummary {
                name: "front_camera".to_string(),
                sensor_type: "rgb_camera".to_string(),
                mount_transform: Transform::default(),
                world_transform: Transform::from_translation(Vec3::new(1.0, 1.1, 4.5)),
            }],
        }],
        jobs: vec![JobRunReport {
            index: 0,
            name: "preview".to_string(),
            kind: "render_one".to_string(),
            status: "success".to_string(),
            output_dir: PathBuf::from("jobs/000_render_one"),
            report_path: PathBuf::from("jobs/000_render_one/report.json"),
            artifacts: vec![ArtifactSummary::new(
                "rgb",
                PathBuf::from("jobs/000_render_one/rgb.ppm"),
                10,
            )],
            error: None,
        }],
    };

    let json = serde_json::to_string_pretty(&report).unwrap();

    assert!(json.contains("\"backend\": \"cpu-preview\""));
    assert!(json.contains("\"kind\": \"render_one\""));
    assert!(json.contains("rgb.ppm"));
    assert!(json.contains("\"robots\""));
    assert!(json.contains("demo_rover"));
    assert!(json.contains("\"sensor_rig\": \"front_rig\""));
    assert!(json.contains("front_camera"));
}

#[test]
fn materialization_report_serializes_source_robot_rig_and_sensors() {
    let report = MaterializationReport {
        source_project: PathBuf::from("examples/projects/robot_sensor_project.json"),
        source_scenario: ScenarioSummary {
            alias: Some("basic_sensor_rig".to_string()),
            path: PathBuf::from("../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json"),
            name: Some("basic_sensor_rig".to_string()),
        },
        robot: "demo_rover".to_string(),
        rig: "front_rig".to_string(),
        output_scenario_path: PathBuf::from("target/materialized_scenario.json"),
        overwrite: true,
        dry_run: false,
        sensors: vec![MountedSensorSummary {
            name: "front_camera".to_string(),
            sensor_type: "rgb_camera".to_string(),
            mount_transform: Transform::from_translation(Vec3::new(1.0, 1.1, 4.5)),
            world_transform: Transform::from_translation(Vec3::new(1.0, 1.1, 4.5)),
        }],
        messages: vec![
            "materialized robot base, rig base, and sensor mount transforms".to_string(),
        ],
    };

    let json = report.to_json_pretty().unwrap();

    assert!(json.contains("\"robot\": \"demo_rover\""));
    assert!(json.contains("\"rig\": \"front_rig\""));
    assert!(json.contains("target/materialized_scenario.json"));
    assert!(json.contains("front_camera"));
}
