use clap::Parser;
use robotics_lab::{
    BackendArg, Cli, Command, PreviewModeArg, ProjectCommand, RobotCommand, run_cli,
};
use std::path::{Path, PathBuf};

#[test]
fn cli_parses_run_scenario_and_backend_flags() {
    let cli = Cli::try_parse_from([
        "robotics_lab",
        "run",
        "--config",
        "examples/lab_project.json",
        "--scenario",
        "basic",
        "--frames",
        "2",
        "--backend",
        "cpu-preview",
        "--out",
        "target/lab",
        "--overwrite",
    ])
    .unwrap();

    match cli.command {
        Command::Run(run) => {
            assert_eq!(run.config.as_path(), Path::new("examples/lab_project.json"));
            assert_eq!(run.scenario.as_deref(), Some("basic"));
            assert_eq!(run.frames, Some(2));
            assert_eq!(run.backend, BackendArg::CpuPreview);
            assert_eq!(run.out.as_deref(), Some(Path::new("target/lab")));
            assert!(run.overwrite);
        }
        other => panic!("expected run command, got {other:?}"),
    }
}

#[test]
fn cli_parses_doctor_scenarios_report_and_placeholder_commands() {
    for args in [
        [
            "robotics_lab",
            "doctor",
            "--config",
            "examples/lab_project.json",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "scenarios",
            "--config",
            "examples/lab_project.json",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "report",
            "--config",
            "examples/lab_project.json",
        ]
        .as_slice(),
        ["robotics_lab", "ui-status"].as_slice(),
        ["robotics_lab", "ros2-status"].as_slice(),
    ] {
        Cli::try_parse_from(args).unwrap();
    }
}

#[test]
fn cli_parses_backend_flags_and_project_commands() {
    let render = Cli::try_parse_from([
        "robotics_lab",
        "render-one",
        "--scenario",
        "basic_sensor_rig",
        "--out",
        "target/lab_render",
        "--backend",
        "rocm",
        "--overwrite",
    ])
    .unwrap();
    assert!(matches!(
        render.command,
        Command::RenderOne {
            backend: BackendArg::Rocm,
            ..
        }
    ));

    let render = Cli::try_parse_from([
        "robotics_lab",
        "render-one",
        "--scenario-path",
        "target/materialized_scenario.json",
        "--out",
        "target/lab_render",
        "--backend",
        "cpu-preview",
        "--overwrite",
    ])
    .unwrap();
    assert!(matches!(
        render.command,
        Command::RenderOne {
            scenario_path: Some(_),
            ..
        }
    ));

    let dataset = Cli::try_parse_from([
        "robotics_lab",
        "dataset",
        "--scenario-path",
        "target/materialized_scenario.json",
        "--frames",
        "4",
        "--out",
        "target/materialized_dataset",
        "--backend",
        "cpu-preview",
        "--overwrite",
    ])
    .unwrap();
    assert!(matches!(
        dataset.command,
        Command::Dataset {
            scenario_path: Some(_),
            ..
        }
    ));

    for args in [
        [
            "robotics_lab",
            "project",
            "inspect",
            "--project",
            "examples/projects/basic_lab_project.json",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "project",
            "list-jobs",
            "--project",
            "examples/projects/basic_lab_project.json",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "project",
            "dry-run",
            "--project",
            "examples/projects/basic_lab_project.json",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "project",
            "run",
            "--project",
            "examples/projects/basic_lab_project.json",
            "--overwrite",
        ]
        .as_slice(),
        [
            "robotics_lab",
            "project",
            "materialize-scenario",
            "--project",
            "examples/projects/robot_sensor_project.json",
            "--out",
            "target/materialized_scenario.json",
            "--overwrite",
        ]
        .as_slice(),
    ] {
        let cli = Cli::try_parse_from(args).unwrap();
        assert!(matches!(cli.command, Command::Project(_)));
    }

    let cli = Cli::try_parse_from([
        "robotics_lab",
        "project",
        "run",
        "--project",
        "examples/projects/basic_lab_project.json",
        "--backend",
        "cpu-preview",
        "--continue-on-error",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Project(ProjectCommand::Run {
            continue_on_error: true,
            ..
        })
    ));
}

#[test]
fn cli_parses_project_materialize_scenario_options() {
    let cli = Cli::try_parse_from([
        "robotics_lab",
        "project",
        "materialize-scenario",
        "--project",
        "examples/projects/robot_sensor_project.json",
        "--scenario",
        "basic_sensor_rig",
        "--robot",
        "demo_rover",
        "--out",
        "target/materialized_scenario.json",
        "--metadata-out",
        "target/materialized_scenario.report.json",
        "--dry-run",
    ])
    .unwrap();

    assert!(matches!(
        cli.command,
        Command::Project(ProjectCommand::MaterializeScenario {
            scenario: Some(_),
            robot: Some(_),
            out: Some(_),
            metadata_out: Some(_),
            dry_run: true,
            ..
        })
    ));
}

#[test]
fn cli_parses_preview_commands() {
    let cli = Cli::try_parse_from([
        "robotics_lab",
        "preview",
        "--scenario",
        "basic_sensor_rig",
        "--backend",
        "rocm",
        "--mode",
        "depth",
        "--frames",
        "4",
        "--width",
        "320",
        "--height",
        "180",
        "--dry-run",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Preview {
            scenario: Some(_),
            backend: BackendArg::Rocm,
            mode: PreviewModeArg::Depth,
            frames: Some(4),
            width: Some(320),
            height: Some(180),
            dry_run: true,
            ..
        }
    ));

    let cli = Cli::try_parse_from([
        "robotics_lab",
        "preview",
        "--scenario-path",
        "../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json",
        "--backend",
        "rocm",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Preview {
            scenario_path: Some(_),
            ..
        }
    ));

    let cli = Cli::try_parse_from([
        "robotics_lab",
        "project",
        "preview",
        "--project",
        "examples/projects/basic_lab_project.json",
        "--backend",
        "rocm",
        "--scenario",
        "basic_sensor_rig",
        "--frames",
        "4",
        "--mode",
        "rgb",
        "--dry-run",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Project(ProjectCommand::Preview {
            backend: Some(BackendArg::Rocm),
            scenario: Some(_),
            frames: Some(4),
            mode: Some(PreviewModeArg::Rgb),
            dry_run: true,
            ..
        })
    ));
}

#[test]
fn cli_parses_robot_commands() {
    let cli = Cli::try_parse_from([
        "robotics_lab",
        "robot",
        "list",
        "--project",
        "examples/projects/robot_sensor_project.json",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Robot(RobotCommand::List { .. })
    ));

    let cli = Cli::try_parse_from([
        "robotics_lab",
        "robot",
        "inspect",
        "--project",
        "examples/projects/robot_sensor_project.json",
        "--robot",
        "demo_rover",
    ])
    .unwrap();
    assert!(matches!(
        cli.command,
        Command::Robot(RobotCommand::Inspect { robot, .. }) if robot == "demo_rover"
    ));
}

#[test]
fn project_inspect_prints_robot_metadata_when_configured() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/projects/robot_sensor_project.json");
    let output = run_cli(
        Cli::try_parse_from([
            "robotics_lab",
            "project",
            "inspect",
            "--project",
            project.to_str().unwrap(),
        ])
        .unwrap(),
    )
    .unwrap();

    assert!(output.contains("robots: 1"));
    assert!(output.contains("default robot: demo_rover"));
    assert!(output.contains("materialization default output:"));
    assert!(output.contains("target/materialized_scenario.json"));
    assert!(output.contains("robot: demo_rover mobile_base"));
    assert!(output.contains("sensor rig: front_rig"));
    assert!(output.contains("mounted sensor: front_camera rgb_camera"));
}
