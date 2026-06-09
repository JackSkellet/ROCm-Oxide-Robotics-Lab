# Changelog

## Unreleased

- Added Milestone 1 project file support with ordered render, dataset, and validation jobs.
- Added batch dry-run and project run orchestration with per-job reports and project-level `run_report.json`.
- Added explicit backend selection for `cpu-preview` and `rocm`, including clear refusal when ROCm is requested without the feature.
- Updated doctor/project docs for backend availability, batch output layout, and current app/workbench scope.
- Added Milestone 2 live preview orchestration through `rocm-oxide-sim` `sim_viewer`.
- Added direct `preview`, project `preview`, preview dry-run planning, finite-frame preview reports, and preview doctor checks.
- Added Milestone 3 robot placeholder config, robot-aware project files, sensor-mounted rig semantics, robot-aware reports, robot CLI inspection, example project, and docs.
- Added Milestone 4 scenario materialization, robot-mounted sensor transform export, `project materialize-scenario`, materialization reports, direct `--scenario-path` render/dataset support, and docs.
- Created the initial Cargo workspace for the robotics lab workbench layer.
- Added project config, scenario catalog, runner, report, UI placeholder, ROS2 placeholder, and CLI app crates.
- Added CPU-preview scenario inspection, one-frame render export, dataset generation, dataset validation, and doctor checks.
- Documented scope boundaries, ROCm-Oxide and `rocm-oxide-sim` relationships, UI plans, ROS2 plans, and roadmap.
