# Relationship To ROCm-Oxide

ROCm-Oxide is the core Rust-first AMD GPU SDK/runtime/toolchain. This repository does not copy ROCm-Oxide internals and does not add a custom GPU runtime.

The lab uses ROCm-Oxide through `rocm-oxide-sim` renderer paths. When GPU work is enabled, the expected direction is:

```text
robotics-lab command
  -> rocm-oxide-sim renderer/dataset API
  -> ROCm-Oxide runtime/toolchain
  -> ROCm/HIP
```

Any missing runtime or compiler capability should be fixed in ROCm-Oxide, then consumed here through published or local path dependencies.
