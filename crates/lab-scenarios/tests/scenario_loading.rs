use lab_project::LabProject;
use lab_scenarios::{ScenarioSelection, load_scenario};
use sim_core::Scene;
use std::fs;

#[test]
fn loads_scenario_alias_and_resolves_scene_path_through_sim_workspace() {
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
                  "width": 64,
                  "height": 48,
                  "vertical_fov_degrees": 55.0
                }
              },
              {
                "name": "roof_lidar",
                "sensor": {
                  "type": "lidar",
                  "horizontal_samples": 16,
                  "vertical_channels": 4
                }
              }
            ]
          },
          "dataset": {
            "frame_count": 2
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
    let loaded = load_scenario(&project, ScenarioSelection::Alias("basic".into())).unwrap();
    let summary = loaded.summary();

    assert_eq!(loaded.config.name, "basic_sensor_rig");
    assert_eq!(
        loaded.config.scene_path,
        sim.join("examples/scenes/boxes_scene.json")
    );
    assert_eq!(summary.rig_name, "front_rig");
    assert_eq!(summary.sensor_count, 2);
    assert_eq!(summary.camera_count, 1);
    assert_eq!(summary.lidar_count, 1);
    assert_eq!(summary.frame_count, 2);
    assert_eq!(summary.width, 64);
    assert_eq!(summary.height, 48);
}

#[test]
fn missing_scenario_file_is_reported_with_resolved_path() {
    let temp = tempfile::tempdir().unwrap();
    let config_path = temp.path().join("lab_project.json");
    fs::write(
        &config_path,
        r#"{
          "name": "Test Robotics Lab",
          "scenario_catalog": {
            "missing": {
              "path": "scenarios/missing.json"
            }
          }
        }"#,
    )
    .unwrap();

    let project = LabProject::load(&config_path).unwrap();
    let err = load_scenario(&project, ScenarioSelection::Alias("missing".into())).unwrap_err();

    assert!(err.to_string().contains("scenarios/missing.json"));
}
