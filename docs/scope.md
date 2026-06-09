# Scope

## In Scope Now

- Scenario orchestration
- Built-in scenario aliases
- Project files and ordered batch jobs
- Explicit `cpu-preview` and `rocm` backend selection
- Live preview launch orchestration through `rocm-oxide-sim` `sim_viewer`
- Synthetic dataset jobs
- Sensor output inspection
- Dataset validation
- Run reports and artifact summaries
- Future GUI planning

## Out Of Scope Now

- Physics
- ROS2 implementation
- URDF import
- OpenUSD import
- Full editor
- Mesh/BVH support
- Robot articulation
- Multi-GPU or cloud orchestration
- Isaac Sim cloning
- Custom GPU runtime work

The first lab layer should stay an app/workbench shell over `rocm-oxide-sim`, not a second simulator implementation.
