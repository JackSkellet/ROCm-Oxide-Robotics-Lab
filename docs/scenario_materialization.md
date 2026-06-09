# Scenario Materialization

Scenario materialization is the explicit file bridge between Robotics Lab robot placeholders and `rocm-oxide-sim` scenario JSON.

Robot placeholders live in project files. Simulator apps consume `ScenarioConfig` files. Materialization loads a project, selects one robot, resolves its mounted sensor rig, composes the transforms, and writes a new simulator-compatible scenario file that can be passed to `--scenario-path`.

## Transform Model

For each sensor mount, Robotics Lab computes:

```text
robot base transform
  * scenario rig base transform
  * sensor mount transform
  = materialized sensor transform
```

The output scenario keeps the original scene path, scenario name, dataset settings, sensor names, sensor types, and sensor configs. It rewrites only the sensor rig transforms:

- `rig.base_transform` is set to identity.
- Each `rig.mounts[].transform` is set to the composed sensor transform.

This makes the generated file inspectable by plain JSON tools and directly consumable by simulator commands that already accept a scenario path.

## Command

```bash
cargo run -p robotics_lab -- project materialize-scenario \
  --project examples/projects/robot_sensor_project.json \
  --out target/materialized_scenario.json \
  --overwrite
```

Dry-run resolves the project, scenario, robot, rig, and output path without writing files:

```bash
cargo run -p robotics_lab -- project materialize-scenario \
  --project examples/projects/robot_sensor_project.json \
  --out target/materialized_scenario_dry_run.json \
  --dry-run
```

Optional selectors:

- `--scenario <alias>` chooses a project or built-in scenario alias.
- `--robot <name>` chooses a robot when a project has more than one.
- `--metadata-out <path>` chooses the sidecar report path.
- `--overwrite` is required when the output scenario already exists.

If no `--out` is supplied, the project may provide:

```json
{
  "materialization": {
    "default_output": "../../target/materialized_scenario.json"
  }
}
```

Relative materialization paths are resolved relative to the project file.

## Reports

Materialization writes a sidecar report next to the scenario by default:

```text
target/materialized_scenario.report.json
```

The report records the source project, source scenario, selected robot, rig, sensor list, composed transforms, output path, overwrite flag, dry-run flag, and notes about current limitations.

## Using Output

The generated scenario can be used with direct commands:

```bash
cargo run -p robotics_lab -- preview --scenario-path target/materialized_scenario.json --backend rocm --dry-run
cargo run -p robotics_lab -- render-one --scenario-path target/materialized_scenario.json --out target/materialized_render --backend cpu-preview --overwrite
cargo run -p robotics_lab -- dataset --scenario-path target/materialized_scenario.json --frames 4 --out target/materialized_dataset --backend cpu-preview --overwrite
```

ROCm runs still require a ROCm feature build and a working local ROCm/HIP device:

```bash
cargo run -p robotics_lab --features rocm -- preview --scenario-path target/materialized_scenario.json --backend rocm --frames 4 --mode rgb
```

## Not Implemented

Materialization does not add physics, articulation, collision, URDF/OpenUSD import, ROS2, robot body rendering, mesh/BVH support, GUI editing, robot dynamics, a custom renderer, or copied simulator internals.

Robot body fields remain metadata. The exported scenario materializes mounted sensor transforms only.
