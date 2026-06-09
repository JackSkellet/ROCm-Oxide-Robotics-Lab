# Testing

Use the full workspace test suite as the CPU-only acceptance gate:

```bash
cargo test
```

Focused Milestone 1 checks:

```bash
cargo test -p lab-project --test project_config
cargo test -p lab-report --test project_report
cargo test -p lab-runner --test project_batch
cargo test -p lab-runner --test preview
cargo test -p robotics_lab --test cli
```

Manual project smoke commands:

```bash
cargo run -p robotics_lab -- project dry-run --project examples/projects/basic_lab_project.json
cargo run -p robotics_lab -- project run --project examples/projects/basic_lab_project.json --overwrite
cargo run -p robotics_lab -- preview --scenario basic_sensor_rig --backend rocm --dry-run
cargo run -p robotics_lab -- project preview --project examples/projects/basic_lab_project.json --backend rocm --dry-run
```
