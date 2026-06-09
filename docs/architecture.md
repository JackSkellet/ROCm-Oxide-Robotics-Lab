# Architecture

`rocm-oxide-robotics-lab` is the application shell. It owns project/session configuration, command-line orchestration, reports, and future workbench integration points.

The layer stack is:

```text
robotics-lab CLI/app
  ↓
rocm-oxide-sim scenario/sensor/dataset APIs
  ↓
ROCm-Oxide GPU runtime/toolchain
  ↓
ROCm/HIP
  ↓
AMD GPU
```

The lab runner loads scenario references, inspects sensor rigs, starts ordered project jobs, copies preview artifacts, writes project reports, and calls validation APIs. Scene primitives, materials, sensor frame conventions, domain randomization, dataset manifests, and render backends remain in `rocm-oxide-sim`.

Robot placeholders live at the app/workbench layer. A project robot names a platform, stores a base transform and optional metadata body, and references a scenario sensor rig. Robotics Lab composes `robot base * rig base * sensor mount` for inspection and reports, but it does not mutate simulator internals or add physics, articulation, robot import, or rendering of robot bodies.

Scenario materialization is the explicit bridge from those project semantics back into simulator inputs. `project materialize-scenario` loads a project and source scenario, selects a robot, writes composed sensor transforms into a cloned `rocm-oxide-sim` `ScenarioConfig`, and stores that JSON on disk. Direct render, dataset, and preview commands consume the generated file through `--scenario-path`; source scenarios are never silently mutated.

The default backend is deterministic `cpu-preview`, so project files, reports, scenario wiring, and validation can be tested without ROCm. The `rocm` backend is opt-in with `--features rocm` and calls the simulator's ROCm renderer path; robotics-lab does not silently fall back to CPU preview when ROCm is explicitly requested.

Live preview uses a process adapter over the sibling `rocm-oxide-sim` `sim_viewer` binary. Robotics Lab resolves project/scenario/backend inputs and launches the viewer command; it does not copy viewer code or add a second rendering implementation.
