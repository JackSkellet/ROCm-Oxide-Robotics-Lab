# UI Plan

The current repository has no heavy GUI dependency and no editor implementation. The `lab-ui-placeholder` crate only reports that status.

The future workbench UI should include:

- Scenario browser
- Sensor preview panes
- Dataset job panel
- Object/rig inspector
- Output artifact browser

The UI should sit over the same project, runner, report, and scenario APIs used by the CLI.
