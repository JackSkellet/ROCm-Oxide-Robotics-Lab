# Workbench Notes

The first workbench layer is intentionally narrow. It resolves project files,
loads scenario JSON from `ROCm-Oxide-Sim`, summarizes sensor rigs, writes
deterministic CPU-preview datasets, validates manifests through
`sim-datasets`, and renders Markdown reports.

The runner does not claim GUI, ROS2, physics, robot-model, mesh, or live-control
support. The placeholder crates exist so callers can surface those gaps as
structured status instead of treating missing integrations as hidden runtime
features.

Use `cargo test` as the CPU-only acceptance gate. ROCm-specific work should add
separate feature-gated tests once the GPU backend is wired through this lab
workspace.
