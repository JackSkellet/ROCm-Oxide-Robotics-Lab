# Live Preview

Robotics Lab live preview is an orchestration layer over `rocm-oxide-sim`'s existing `sim_viewer` binary. It does not implement a new viewer, renderer, editor, physics loop, or GUI shell.

The current integration uses a small process adapter in `lab-runner`. The adapter resolves a scenario, checks the sibling simulator checkout, and launches:

```bash
cargo run -p sim_viewer --features rocm -- --scenario <path> --mode <mode>
```

from the `ROCm-Oxide-Sim` repository.

## Scenario Preview

Direct preview commands support built-in aliases and explicit scenario paths:

```bash
cargo run -p robotics_lab -- preview --scenario basic_sensor_rig --backend rocm
cargo run -p robotics_lab -- preview --scenario randomized_boxes_rig --backend rocm
cargo run -p robotics_lab -- preview --scenario-path ../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json --backend rocm
cargo run -p robotics_lab -- preview --scenario-path target/materialized_scenario.json --backend rocm
```

Dry-run resolves the command without launching the viewer:

```bash
cargo run -p robotics_lab -- preview --scenario basic_sensor_rig --backend rocm --dry-run
```

## Project Preview

Project preview loads a project file and resolves a scenario from `--scenario`, the project's optional `preview.default_scenario`, or a single scenario entry. If a project has multiple scenarios and no default, pass `--scenario`.

```bash
cargo run -p robotics_lab -- project preview --project examples/projects/basic_lab_project.json --backend rocm
cargo run -p robotics_lab -- project preview --project examples/projects/basic_lab_project.json --backend rocm --scenario basic_sensor_rig
```

Robot-mounted sensor transforms are not hidden inside preview planning. Use `project materialize-scenario` first, then pass the generated file to direct `preview --scenario-path` when the viewer should consume composed sensor poses. See `docs/scenario_materialization.md`.

## Modes

Supported modes match `sim_viewer` today:

- `rgb`
- `depth`
- `segmentation`

LiDAR preview mode is not exposed because `sim_viewer` does not currently provide a LiDAR display mode.

## Finite-Frame Smoke Runs

Finite preview runs pass `--frames` through to `sim_viewer` and wait for process exit:

```bash
cargo run -p robotics_lab --features rocm -- preview --scenario basic_sensor_rig --backend rocm --frames 4 --mode rgb
cargo run -p robotics_lab --features rocm -- preview --scenario basic_sensor_rig --backend rocm --frames 4 --mode depth
cargo run -p robotics_lab --features rocm -- preview --scenario basic_sensor_rig --backend rocm --frames 4 --mode segmentation
```

Finite runs write:

```text
target/lab_preview/<scenario>/<mode>/preview_report.json
```

The report includes scenario path, backend, mode, frames, dimensions, command, and exit status.

## Backend Behavior

`--backend rocm` launches `sim_viewer` with `--features rocm` and requires building `robotics_lab` with `--features rocm` for real launches. Dry-run can still construct the command in default builds.

`--backend cpu-preview` dry-run resolves the scenario and explains that live preview currently requires `rocm`. Real CPU-preview launch is refused rather than faking a live viewer.

There is no silent fallback from `rocm` to `cpu-preview`.
