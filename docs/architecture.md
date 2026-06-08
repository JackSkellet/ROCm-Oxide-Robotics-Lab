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

The lab runner loads scenario references, inspects sensor rigs, starts dataset jobs, copies preview artifacts, and calls validation APIs. Scene primitives, materials, sensor frame conventions, domain randomization, dataset manifests, and render backends remain in `rocm-oxide-sim`.

The first implementation uses deterministic CPU preview outputs by default so project files, reports, scenario wiring, and validation can be tested without ROCm. The `rocm` feature is reserved for opt-in GPU backend work through the simulator renderer crates.
