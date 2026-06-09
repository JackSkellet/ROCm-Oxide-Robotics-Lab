use std::path::PathBuf;

use lab_project::ScenarioRef;
use lab_runner::{
    BackendPreference, PreviewMode, PreviewRequest, RunnerConfig, RunnerError, plan_preview,
    run_preview,
};

fn lab_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn preview_plan_builds_rocm_sim_viewer_command() {
    let plan = plan_preview(PreviewRequest {
        config: RunnerConfig {
            lab_root: lab_root(),
        },
        scenario: ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        backend: BackendPreference::Rocm,
        mode: PreviewMode::Depth,
        frames: Some(4),
        width: Some(320),
        height: Some(180),
        dry_run: true,
    })
    .unwrap();

    assert_eq!(plan.backend, BackendPreference::Rocm);
    assert_eq!(plan.mode, PreviewMode::Depth);
    assert!(plan.scenario_path.ends_with("basic_sensor_rig.json"));
    let command = plan.command.unwrap();
    assert!(command.sim_repo_path.ends_with("ROCm-Oxide-Sim"));
    assert_eq!(
        command.cargo_args(),
        vec![
            "run",
            "-p",
            "sim_viewer",
            "--features",
            "rocm",
            "--",
            "--scenario",
            command.scenario_path.to_str().unwrap(),
            "--mode",
            "depth",
            "--frames",
            "4",
            "--width",
            "320",
            "--height",
            "180",
        ]
    );
}

#[test]
fn cpu_preview_launch_is_refused_without_fake_viewer() {
    let err = run_preview(PreviewRequest {
        config: RunnerConfig {
            lab_root: lab_root(),
        },
        scenario: ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        backend: BackendPreference::CpuPreview,
        mode: PreviewMode::Rgb,
        frames: Some(1),
        width: None,
        height: None,
        dry_run: false,
    })
    .unwrap_err();

    assert!(matches!(err, RunnerError::PreviewRequiresRocm));
}

#[test]
fn rocm_preview_launch_is_refused_without_rocm_feature() {
    if cfg!(feature = "rocm") {
        return;
    }

    let err = run_preview(PreviewRequest {
        config: RunnerConfig {
            lab_root: lab_root(),
        },
        scenario: ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        backend: BackendPreference::Rocm,
        mode: PreviewMode::Rgb,
        frames: Some(1),
        width: None,
        height: None,
        dry_run: false,
    })
    .unwrap_err();

    assert!(matches!(err, RunnerError::RocmFeatureDisabled));
}

#[test]
fn missing_sim_viewer_path_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let err = plan_preview(PreviewRequest {
        config: RunnerConfig {
            lab_root: temp.path().to_path_buf(),
        },
        scenario: ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        backend: BackendPreference::Rocm,
        mode: PreviewMode::Rgb,
        frames: Some(1),
        width: None,
        height: None,
        dry_run: true,
    })
    .unwrap_err();

    assert!(matches!(err, RunnerError::SimViewerUnavailable { .. }));
}
