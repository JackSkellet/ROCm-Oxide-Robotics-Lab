# Batch Jobs

Project batch jobs run the ordered `jobs` list from a project file.

Useful commands:

```bash
cargo run -p robotics_lab -- project inspect --project examples/projects/basic_lab_project.json
cargo run -p robotics_lab -- project list-jobs --project examples/projects/basic_lab_project.json
cargo run -p robotics_lab -- project dry-run --project examples/projects/basic_lab_project.json
cargo run -p robotics_lab -- project run --project examples/projects/basic_lab_project.json --overwrite
```

`project dry-run` resolves the backend, scenario references, run output root, per-job output directories, and whether existing outputs require `--overwrite`. It does not render or write datasets.

`project run` executes jobs in listed order and stops on the first failure by default. `--continue-on-error` records failures and continues with later jobs when possible.

The deterministic default run id is `latest`; callers can override it with `--run-id`.

Output layout:

```text
target/lab_runs/<project_name>/<run_id>/
├── run_report.json
└── jobs/
    ├── 000_render_one/
    │   ├── rgb.ppm
    │   ├── depth_preview.pgm
    │   ├── segmentation_preview.ppm
    │   ├── lidar_preview.pgm
    │   └── report.json
    ├── 001_dataset/
    │   ├── dataset_manifest.json
    │   └── report.json
    └── 002_validate/
        └── report.json
```

Reports record the backend used, job order, job status, output paths, errors, artifact summaries, and any configured placeholder robot summaries.

Robot-mounted sensor transforms can be exported before running direct commands:

```bash
cargo run -p robotics_lab -- project materialize-scenario \
  --project examples/projects/robot_sensor_project.json \
  --out target/materialized_scenario.json \
  --overwrite

cargo run -p robotics_lab -- dataset \
  --scenario-path target/materialized_scenario.json \
  --frames 4 \
  --out target/materialized_dataset \
  --backend cpu-preview \
  --overwrite
```

`project run` continues to execute the scenarios named by the project file and records robot metadata in reports. It does not silently rewrite source scenarios. See `docs/scenario_materialization.md`.
