use clap::Parser;
use robotics_lab::{BackendArg, Cli, Command};
use std::path::Path;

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
