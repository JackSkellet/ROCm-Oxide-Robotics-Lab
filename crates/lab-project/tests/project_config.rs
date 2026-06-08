use lab_project::{LabProject, ProjectError};
use std::fs;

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
