# Robot Placeholders

Milestone 3 adds robot placeholders at the Robotics Lab project layer. A robot placeholder is a named platform with a base transform, a simple optional body description, and a sensor rig mounted relative to that base.

It is not a physics body, articulated robot, URDF/OpenUSD asset, mesh, BVH, ROS2 node, controller, or renderer feature. Robotics Lab records the semantics and reports the composed sensor poses, while `rocm-oxide-sim` still owns scene, sensor, dataset, validation, and preview rendering behavior.

## Project Schema

Projects may contain a `robots` array:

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

`sensor_rig` must match the `rig.name` in one of the project scenarios. Missing rig references are rejected by robot inspection, project dry-run, project run, and project preview planning.

`kind` accepts `static_platform`, `mobile_base`, `aerial_drone`, `underwater_vehicle`, or a custom string. The legacy `robot` field is still accepted for older project files, but new files should prefer `robots`.

## Transform Semantics

Robotics Lab uses the same CPU-only `sim_core::Transform` shape as `rocm-oxide-sim`: translation, Euler rotation in radians, and scale.

Sensor rig mounting composes transforms as:

```text
robot base transform
  * scenario rig base transform
  * sensor mount transform
  = robot-mounted sensor world transform
```

Normal project inspection, render, dataset, and preview commands leave source simulator scenarios unchanged. Reports and CLI inspection show the robot-aware composed sensor poses so future robotics workflows can consume stable metadata before physics or robot import exists.

Milestone 4 adds an explicit materialization command for cases where a simulator-compatible scenario JSON should contain those composed sensor transforms:

```bash
cargo run -p robotics_lab -- project materialize-scenario \
  --project examples/projects/robot_sensor_project.json \
  --out target/materialized_scenario.json \
  --overwrite
```

The generated file sets the output rig base to identity and writes each mounted sensor transform as `robot base * rig base * mount`. See `docs/scenario_materialization.md`.

## Commands

```bash
cargo run -p robotics_lab -- project inspect --project examples/projects/robot_sensor_project.json
cargo run -p robotics_lab -- robot list --project examples/projects/robot_sensor_project.json
cargo run -p robotics_lab -- robot inspect --project examples/projects/robot_sensor_project.json --robot demo_rover
cargo run -p robotics_lab -- project materialize-scenario --project examples/projects/robot_sensor_project.json --out target/materialized_scenario.json --overwrite
```

Project `dry-run`, `run`, and `preview --dry-run` also include robot summaries when a project defines robots.

## Current Limits

- Robot bodies are metadata only and are not inserted into rendered scenes.
- No physics, collision, mass, joints, articulation, controller, or dynamics exist.
- No URDF, OpenUSD, ROS2 bridge, GUI editor, mesh, or BVH integration exists.
- LiDAR rendering and datasets still use the simulator's current sensor paths; Robotics Lab only adds robot-mounted metadata.

Future milestones can use these names, base transforms, rig references, and composed poses as the bridge into physics, robot import, UI editing, and ROS2 TF publishing.
