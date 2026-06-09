# Backend Selection

Robotics Lab requires explicit backend selection for render and dataset work.

## `cpu-preview`

`cpu-preview` is the default backend. It writes deterministic preview RGB, depth, segmentation, and LiDAR artifacts through `rocm-oxide-sim` dataset APIs without requiring ROCm.

Use it for:

- project file validation
- command and report testing
- CPU-only CI
- deterministic artifact smoke checks

```bash
cargo run -p robotics_lab -- render-one --scenario basic_sensor_rig --backend cpu-preview --out target/lab_render_cpu --overwrite
```

## `rocm`

`rocm` uses the `sim-render-rocm` renderer path from `rocm-oxide-sim`. It requires compiling the app with the `rocm` feature and running on a machine with usable ROCm/HIP and AMD GPU access.

```bash
cargo run -p robotics_lab --features rocm -- render-one --scenario basic_sensor_rig --backend rocm --out target/lab_render_rocm --overwrite
```

Default builds refuse `--backend rocm` with a clear error. Robotics Lab never silently falls back from `rocm` to `cpu-preview`.

Validation is file-based and can validate datasets produced by either backend.

Live preview is stricter than dataset generation. Real preview launch currently requires `--backend rocm` and uses `rocm-oxide-sim`'s `sim_viewer` with `--features rocm`. `cpu-preview` dry-runs are allowed for planning, but real CPU-preview live launch is refused because Robotics Lab does not fake a viewer.
