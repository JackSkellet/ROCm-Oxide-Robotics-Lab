# Roadmap

## Milestone 0

- CLI app shell
- Scenario catalog
- Render-one
- Dataset
- Validate
- Doctor

## Milestone 1

- Project files and batch jobs
- Runtime backend selection with `cpu-preview` as the deterministic default
- Ordered `render_one`, `dataset`, and `validate` project jobs
- `project inspect`, `project list-jobs`, `project dry-run`, and `project run`
- Per-job reports plus a project-level `run_report.json`

## Milestone 2

- Live viewer integration from robotics-lab
- Open a scenario or project and launch a live preview cleanly
- Direct `preview` and `project preview` commands
- Finite-frame RGB, depth, and segmentation smoke runs through `sim_viewer`
- No physics work yet

## Milestone 3

- Robot placeholder and sensor-mounted rig semantics
- Project-level `robots` config with simple platform kinds, base transforms, and metadata-only bodies
- Robot-aware project inspection, dry-run/run reports, preview planning, and robot list/inspect commands
- No physics, joints, URDF/OpenUSD, ROS2 implementation, GUI editor, mesh/BVH, or robot body rendering yet

## Milestone 4

- Materialized scenarios from robot-mounted sensor rigs
- Explicit `project materialize-scenario` command
- `rocm-oxide-sim`-compatible scenario JSON output with composed sensor transforms
- Materialization reports and direct `--scenario-path` consumption for preview, render, and dataset commands
- No physics, collision, robot dynamics, URDF/OpenUSD, ROS2, GUI editor, mesh/BVH, or robot body rendering yet

## Milestone 5

- Physics backend integration

## Milestone 6

- ROS2 bridge

## Milestone 7

- URDF import

## Milestone 8

- GUI/editor
