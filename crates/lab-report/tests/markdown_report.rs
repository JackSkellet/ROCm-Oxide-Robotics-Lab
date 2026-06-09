use lab_report::{ReportInput, render_markdown_report};
use lab_runner::RunReport;
use lab_scenarios::ScenarioSummary;
use std::path::PathBuf;

#[test]
fn markdown_report_mentions_scenario_backend_outputs_and_placeholders() {
    let report = RunReport {
        project_name: "Test Robotics Lab".to_string(),
        scenario_name: "basic_sensor_rig".to_string(),
        scenario_path: PathBuf::from("examples/scenarios/basic_sensor_rig.json"),
        scene_path: PathBuf::from("examples/scenes/boxes_scene.json"),
        backend_label: "cpu-preview".to_string(),
        output_dir: PathBuf::from("target/robotics_lab/basic_sensor_rig"),
        manifest_path: PathBuf::from("target/robotics_lab/basic_sensor_rig/dataset_manifest.json"),
        frame_count: 2,
        sensor_count: 2,
        robots: Vec::new(),
    };
    let summary = ScenarioSummary {
        name: "basic_sensor_rig".to_string(),
        path: PathBuf::from("examples/scenarios/basic_sensor_rig.json"),
        scene_path: PathBuf::from("examples/scenes/boxes_scene.json"),
        rig_name: "front_rig".to_string(),
        sensor_count: 2,
        camera_count: 1,
        lidar_count: 1,
        frame_count: 2,
        width: 640,
        height: 360,
        domain_randomization: false,
        lidar_enabled: true,
    };

    let markdown = render_markdown_report(ReportInput {
        run: Some(report),
        scenario: Some(summary),
        component_statuses: vec![
            ("ui".to_string(), "placeholder".to_string()),
            ("ros2".to_string(), "placeholder".to_string()),
        ],
    });

    assert!(markdown.contains("# ROCm-Oxide Robotics Lab Report"));
    assert!(markdown.contains("basic_sensor_rig"));
    assert!(markdown.contains("cpu-preview"));
    assert!(markdown.contains("dataset_manifest.json"));
    assert!(markdown.contains("ui: placeholder"));
    assert!(markdown.contains("ros2: placeholder"));
}
