use lab_project::LabProject;
use lab_runner::{BackendPreference, RunRequest, run_lab_scenario};
use lab_scenarios::ScenarioSelection;
use sim_core::Scene;
use sim_datasets::validate_dataset;
use std::fs;

#[test]
fn cpu_preview_run_writes_a_valid_dataset_and_manifest() {
    let temp = tempfile::tempdir().unwrap();
    let sim = temp.path().join("ROCm-Oxide-Sim");
    fs::create_dir_all(sim.join("examples/scenes")).unwrap();
    fs::create_dir_all(sim.join("examples/scenarios")).unwrap();
    fs::write(
        sim.join("examples/scenes/boxes_scene.json"),
        serde_json::to_string_pretty(&Scene::default_sensor_scene()).unwrap(),
    )
    .unwrap();
    fs::write(
        sim.join("examples/scenarios/basic_sensor_rig.json"),
        r#"{
          "name": "basic_sensor_rig",
          "scene_path": "examples/scenes/boxes_scene.json",
          "rig": {
            "name": "front_rig",
            "mounts": [
              {
                "name": "front_camera",
                "sensor": {
                  "type": "rgb_camera",
                  "width": 32,
                  "height": 24,
                  "vertical_fov_degrees": 55.0
                }
              },
              {
                "name": "roof_lidar",
                "sensor": {
                  "type": "lidar",
                  "horizontal_samples": 8,
                  "vertical_channels": 2
                }
              }
            ]
          },
          "dataset": {
            "frame_count": 4,
            "seed": 99
          }
        }"#,
    )
    .unwrap();
    let config_path = temp.path().join("lab_project.json");
    fs::write(
        &config_path,
        r#"{
          "name": "Test Robotics Lab",
          "sim_workspace": "ROCm-Oxide-Sim",
          "output_root": "target/lab-output",
          "default_scenario": "basic",
          "scenario_catalog": {
            "basic": {
              "path": "ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json"
            }
          }
        }"#,
    )
    .unwrap();
    let project = LabProject::load(&config_path).unwrap();
    let output_dir = temp.path().join("dataset");

    let report = run_lab_scenario(
        &project,
        RunRequest {
            scenario: ScenarioSelection::Alias("basic".into()),
            backend: BackendPreference::CpuPreview,
            output_dir: Some(output_dir.clone()),
            frame_count: Some(2),
            overwrite: true,
        },
    )
    .unwrap();

    assert_eq!(report.project_name, "Test Robotics Lab");
    assert_eq!(report.scenario_name, "basic_sensor_rig");
    assert_eq!(report.backend_label, "cpu-preview");
    assert_eq!(report.frame_count, 2);
    assert_eq!(report.output_dir, output_dir);
    assert!(report.manifest_path.exists());
    assert!(output_dir.join("rgb/frame_000001.ppm").exists());
    assert!(output_dir.join("lidar_range/frame_000001.f32").exists());
    assert_eq!(validate_dataset(&output_dir).unwrap().frame_count, 2);
}
