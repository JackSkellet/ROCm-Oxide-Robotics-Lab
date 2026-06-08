# ROCm-Oxide Robotics Lab

`rocm-oxide-robotics-lab` is an experimental AMD-native robotics simulation workbench built on `rocm-oxide-sim` and ROCm-Oxide. It focuses first on sensor simulation, synthetic data generation, and scenario orchestration.

It is the application/workbench layer. `rocm-oxide-sim` owns reusable simulation, sensor, scenario, dataset, and validation APIs. ROCm-Oxide owns the Rust-first AMD GPU SDK/runtime/toolchain. This repo should orchestrate those layers, not copy their internals.

## What It Is Not

This is not an Isaac Sim clone. The first shell does not implement physics, ROS2, URDF, OpenUSD, mesh/BVH rendering, robot articulation, a full GUI editor, zero-copy Vulkan/HIP interop, cloud orchestration, multi-GPU scheduling, or a custom GPU runtime.

## Workspace

```text
crates/lab-project            Project/session JSON and path resolution
crates/lab-scenarios          Built-in scenario catalog and scenario loading
crates/lab-runner             Scenario inspection, CPU-preview dataset runs, validation, doctor
crates/lab-report             JSON/text/Markdown report helpers
crates/lab-ui-placeholder     Future UI status only, no GUI dependency
crates/lab-ros2-placeholder   Future ROS2 status only, no ROS2 dependency
apps/robotics_lab             Main CLI app
examples/projects/            Example lab project configs
```

## Local Dependency Layout

The intended temporary local layout is:

```text
workspace-root/
  ROCm-Oxide/
  rocm-oxide-sim/
  rocm-oxide-robotics-lab/
```

This checkout currently uses the case-sensitive sibling directory `../ROCm-Oxide-Sim`, so Cargo path dependencies point at that local folder. This is temporary until the simulator crates are published.

## Quick Commands

```bash
cargo run -p robotics_lab -- list-scenarios
cargo run -p robotics_lab -- inspect-scenario --scenario basic_sensor_rig
cargo run -p robotics_lab -- render-one --scenario basic_sensor_rig --out target/lab_render --overwrite
cargo run -p robotics_lab -- dataset --scenario randomized_boxes_rig --frames 8 --out target/lab_dataset --overwrite
cargo run -p robotics_lab -- validate --dataset target/lab_dataset
cargo run -p robotics_lab -- doctor
```

Explicit scenario paths are supported:

```bash
cargo run -p robotics_lab -- inspect-scenario --scenario-path ../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json
```

## CPU-Only Behavior

Default builds do not require ROCm. These commands work CPU-only:

- `list-scenarios`
- `inspect-scenario`
- `doctor`
- `render-one`, using deterministic CPU preview outputs
- `dataset`, using deterministic CPU preview outputs
- `validate`
- `cargo test`

The `rocm` feature is wired through to `sim-render-rocm/rocm` for opt-in GPU backend work, but the first lab shell keeps CPU-preview orchestration as the default path.

## Built-In Scenarios

The scenario catalog maps:

- `basic_sensor_rig` -> `../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json`
- `randomized_boxes_rig` -> `../ROCm-Oxide-Sim/examples/scenarios/randomized_boxes_rig.json`

## Current Limitations

The lab writes preview datasets and reports, but it does not simulate dynamics, import robot descriptions, launch ROS2 nodes, edit scenes graphically, or add new simulator primitives. Those belong to later milestones or lower layers.
