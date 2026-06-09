# Project Files

Project files describe a reusable robotics-lab workbench session. They are JSON files owned by `lab-project`; the CLI example lives at `examples/projects/basic_lab_project.json`.

The current schema includes:

- `name`: project name used in reports and run output paths.
- `description`: optional human-readable context.
- `sim_workspace`: temporary local path to the sibling `ROCm-Oxide-Sim` checkout.
- `output_root`: default root for project run outputs.
- `scenarios`: named scenario references used by the workbench.
- `jobs`: ordered batch jobs.
- `robots`: optional robot placeholders with base transforms and mounted sensor rigs.
- `default_robot`: optional robot name used by materialization when multiple robots are present.
- `materialization`: optional defaults for generated scenario output.
- `runtime`: backend and backend-specific options.
- `preview`: optional live-preview defaults.

Scenario references use either a built-in alias or an explicit path:

```json
{ "kind": "built_in", "alias": "basic_sensor_rig" }
```

```json
{ "kind": "path", "path": "../ROCm-Oxide-Sim/examples/scenarios/basic_sensor_rig.json" }
```

Ordered jobs currently support:

- `render_one`: render one frame and copy preview artifacts into the job folder.
- `dataset`: generate a synthetic dataset.
- `validate`: validate a dataset, usually by referencing an earlier dataset job.

Example runtime section:

```json
{
  "runtime": {
    "backend": "cpu-preview",
    "cpu_preview_options": { "deterministic": true },
    "rocm_options": { "require_device": true }
  }
}
```

The `cpu-preview` backend is the default. `rocm` is explicit and requires building the CLI with `--features rocm`.

Optional robot placeholders:

```json
{
  "robots": [
    {
      "name": "demo_rover",
      "kind": "mobile_base",
      "base_transform": {
        "translation": { "x": 1.0, "y": 0.0, "z": 0.0 },
        "rotation": { "roll": 0.0, "pitch": 0.0, "yaw": 0.0 },
        "scale": { "x": 1.0, "y": 1.0, "z": 1.0 }
      },
      "body": {
        "primitive": {
          "kind": "box",
          "half_extents": { "x": 0.7, "y": 0.25, "z": 0.45 }
        },
        "object_id": 91,
        "material": "matte_gray"
      },
      "sensor_rig": "front_rig"
    }
  ]
}
```

`sensor_rig` must match a scenario `rig.name`. Robotics Lab composes robot base, scenario rig base, and sensor mount transforms for reports and inspection. Reports include the robot base transform, rig base transform, effective rig base transform, body summary, and mounted sensor world transforms. Robot bodies are not rendered or simulated yet. See `docs/robot_placeholders.md`.

Optional materialization defaults:

```json
{
  "default_robot": "demo_rover",
  "materialization": {
    "default_output": "../../target/materialized_scenario.json"
  }
}
```

`project materialize-scenario` writes a `rocm-oxide-sim` `ScenarioConfig` JSON with robot-composed sensor mount transforms. Existing direct commands can consume that generated file through `--scenario-path`:

```bash
cargo run -p robotics_lab -- project materialize-scenario --project examples/projects/robot_sensor_project.json --overwrite
cargo run -p robotics_lab -- dataset --scenario-path target/materialized_scenario.json --frames 4 --out target/materialized_dataset --backend cpu-preview --overwrite
```

See `docs/scenario_materialization.md`.

Optional preview defaults:

```json
{
  "preview": {
    "default_scenario": "basic_sensor_rig",
    "default_mode": "rgb",
    "backend": "rocm"
  }
}
```

Project preview uses these defaults when `project preview` is run without explicit `--scenario`, `--mode`, or `--backend` overrides.
