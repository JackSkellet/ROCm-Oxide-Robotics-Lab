//! CLI parsing and command dispatch for the robotics lab app.

use clap::{Args, Parser, Subcommand, ValueEnum};
use lab_project::LabProject;
use lab_report::{ReportInput, render_markdown_report};
use lab_ros2_placeholder::ros2_placeholder_status;
use lab_runner::{
    BackendPreference, DatasetRequest, InspectScenarioRequest, MaterializeScenarioRequest,
    PreviewRequest, ProjectDryRunRequest, ProjectPreviewRequest, ProjectRunRequest,
    RenderOneRequest, RunRequest, RunnerConfig, ValidateDatasetRequest, doctor, dry_run_project,
    generate_dataset, inspect_robot, inspect_scenario, materialize_scenario, render_one,
    robot_summaries, run_lab_scenario, run_preview, run_project, run_project_preview,
    validate_dataset as validate_dataset_command,
};
use lab_scenarios::{
    ScenarioCatalog, ScenarioSelection, load_scenario, scenario_ref_from_cli,
    sim_root_from_lab_root,
};
use lab_ui_placeholder::ui_placeholder_status;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

type AppResult<T> = Result<T, Box<dyn Error>>;

#[derive(Debug, Parser)]
#[command(
    name = "robotics_lab",
    about = "Workbench shell for ROCm-Oxide simulator robotics scenarios."
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        default_value = "examples/projects/basic_lab_project.json"
    )]
    pub config: PathBuf,
    #[command(subcommand)]
    pub command: Command,
}

pub use Command as Commands;

#[derive(Debug, Subcommand)]
pub enum Command {
    Doctor,
    Scenarios,
    #[command(name = "list-scenarios")]
    ListScenarios,
    Run(RunArgs),
    Report {
        #[arg(long)]
        scenario: Option<String>,
    },
    #[command(name = "inspect-scenario")]
    InspectScenario {
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        scenario_path: Option<PathBuf>,
    },
    Preview {
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        scenario_path: Option<PathBuf>,
        #[arg(long, value_enum)]
        backend: BackendArg,
        #[arg(long, value_enum, default_value_t = PreviewModeArg::Rgb)]
        mode: PreviewModeArg,
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        dry_run: bool,
    },
    #[command(name = "render-one")]
    RenderOne {
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        scenario_path: Option<PathBuf>,
        #[arg(short = 'o', long = "out", alias = "output")]
        out: PathBuf,
        #[arg(long, value_enum, default_value_t = BackendArg::CpuPreview)]
        backend: BackendArg,
        #[arg(long)]
        overwrite: bool,
    },
    Dataset {
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        scenario_path: Option<PathBuf>,
        #[arg(long)]
        frames: u32,
        #[arg(short = 'o', long = "out", alias = "output")]
        out: PathBuf,
        #[arg(long, value_enum, default_value_t = BackendArg::CpuPreview)]
        backend: BackendArg,
        #[arg(long)]
        overwrite: bool,
    },
    Validate {
        #[arg(long)]
        dataset: PathBuf,
    },
    #[command(name = "ui-status")]
    UiStatus,
    #[command(name = "ros2-status")]
    Ros2Status,
    #[command(subcommand)]
    Project(ProjectCommand),
    #[command(subcommand)]
    Robot(RobotCommand),
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(skip = PathBuf::from("examples/lab_project.json"))]
    pub config: PathBuf,
    #[arg(long)]
    pub scenario: Option<String>,
    #[arg(long)]
    pub frames: Option<u32>,
    #[arg(long, value_enum, default_value_t = BackendArg::CpuPreview)]
    pub backend: BackendArg,
    #[arg(short = 'o', long = "out", alias = "output")]
    pub out: Option<PathBuf>,
    #[arg(long)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BackendArg {
    CpuPreview,
    Rocm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PreviewModeArg {
    Rgb,
    Depth,
    Segmentation,
}

#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    Inspect {
        #[arg(long)]
        project: PathBuf,
    },
    #[command(name = "list-jobs")]
    ListJobs {
        #[arg(long)]
        project: PathBuf,
    },
    #[command(name = "dry-run")]
    DryRun {
        #[arg(long)]
        project: PathBuf,
        #[arg(long, value_enum)]
        backend: Option<BackendArg>,
        #[arg(long)]
        run_id: Option<String>,
        #[arg(long)]
        overwrite: bool,
    },
    Run {
        #[arg(long)]
        project: PathBuf,
        #[arg(long, value_enum)]
        backend: Option<BackendArg>,
        #[arg(long)]
        run_id: Option<String>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        continue_on_error: bool,
    },
    Preview {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long, value_enum)]
        backend: Option<BackendArg>,
        #[arg(long, value_enum)]
        mode: Option<PreviewModeArg>,
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        dry_run: bool,
    },
    #[command(name = "materialize-scenario")]
    MaterializeScenario {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        robot: Option<String>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        metadata_out: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum RobotCommand {
    List {
        #[arg(long)]
        project: PathBuf,
    },
    Inspect {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        robot: String,
    },
}

impl std::fmt::Display for BackendArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CpuPreview => f.write_str("cpu-preview"),
            Self::Rocm => f.write_str("rocm"),
        }
    }
}

impl From<BackendArg> for BackendPreference {
    fn from(value: BackendArg) -> Self {
        match value {
            BackendArg::CpuPreview => Self::CpuPreview,
            BackendArg::Rocm => Self::Rocm,
        }
    }
}

impl From<PreviewModeArg> for lab_runner::PreviewMode {
    fn from(value: PreviewModeArg) -> Self {
        match value {
            PreviewModeArg::Rgb => Self::Rgb,
            PreviewModeArg::Depth => Self::Depth,
            PreviewModeArg::Segmentation => Self::Segmentation,
        }
    }
}

pub fn run_from_env() -> AppResult<String> {
    run_cli(Cli::parse())
}

pub fn run_cli(cli: Cli) -> AppResult<String> {
    match cli.command {
        Command::Doctor => doctor_command(cli.config),
        Command::Scenarios | Command::ListScenarios => scenarios(cli.config),
        Command::Run(args) => run(cli.config, args),
        Command::Report { scenario } => report(cli.config, scenario),
        Command::InspectScenario {
            scenario,
            scenario_path,
        } => inspect(cli.config, scenario, scenario_path),
        Command::Preview {
            scenario,
            scenario_path,
            backend,
            mode,
            frames,
            width,
            height,
            dry_run,
        } => preview_command(
            cli.config,
            scenario,
            scenario_path,
            backend,
            mode,
            frames,
            width,
            height,
            dry_run,
        ),
        Command::RenderOne {
            scenario,
            scenario_path,
            out,
            backend,
            overwrite,
        } => render_one_command(cli.config, scenario, scenario_path, out, backend, overwrite),
        Command::Dataset {
            scenario,
            scenario_path,
            frames,
            out,
            backend,
            overwrite,
        } => dataset_command(
            cli.config,
            scenario,
            scenario_path,
            frames,
            out,
            backend,
            overwrite,
        ),
        Command::Validate { dataset } => validate(dataset),
        Command::UiStatus => {
            let status = ui_placeholder_status();
            Ok(format!("{}: {}", status.component, status.status))
        }
        Command::Ros2Status => {
            let status = ros2_placeholder_status();
            Ok(format!("{}: {}", status.component, status.status))
        }
        Command::Project(command) => project_command(command),
        Command::Robot(command) => robot_command(command),
    }
}

fn doctor_command(config: PathBuf) -> AppResult<String> {
    let project = LabProject::load(&config)?;
    let lab_root = lab_root_from_config(&config);
    let report = doctor(RunnerConfig { lab_root })?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", project.name())?;
    writeln!(
        &mut output,
        "sim workspace: {}",
        project.sim_workspace_path().display()
    )?;
    writeln!(
        &mut output,
        "output root: {}",
        project.output_root().display()
    )?;
    if let Some(default) = project.default_scenario() {
        writeln!(&mut output, "default scenario: {default}")?;
    }
    for check in report.checks {
        writeln!(
            &mut output,
            "check: {} {:?} {}",
            check.name, check.status, check.message
        )?;
    }
    Ok(output)
}

fn scenarios(config: PathBuf) -> AppResult<String> {
    let project = LabProject::load(&config)?;
    let lab_root = lab_root_from_config(&config);
    let catalog = ScenarioCatalog::from_lab_root(&lab_root);
    let mut output = String::new();
    writeln!(&mut output, "built-in scenarios:")?;
    for scenario in catalog.built_ins() {
        writeln!(
            &mut output,
            "- {}: {}",
            scenario.alias,
            sim_root_from_lab_root(&lab_root)
                .join(scenario.path)
                .display()
        )?;
    }
    if !project.scenarios.is_empty() {
        writeln!(&mut output, "project scenarios:")?;
        for scenario in &project.scenarios {
            writeln!(&mut output, "- {scenario:?}")?;
        }
    }
    Ok(output)
}

fn run(config: PathBuf, args: RunArgs) -> AppResult<String> {
    let project = LabProject::load(&config)?;
    let report = run_lab_scenario(
        &project,
        RunRequest {
            scenario: ScenarioSelection::from_optional_selector(args.scenario),
            backend: args.backend.into(),
            output_dir: args.out.map(resolve_cli_path),
            frame_count: args.frames,
            overwrite: args.overwrite,
        },
    )?;
    Ok(render_markdown_report(ReportInput {
        run: Some(report),
        scenario: None::<lab_scenarios::ScenarioSummary>,
        component_statuses: component_status_lines(),
    }))
}

fn report(config: PathBuf, scenario: Option<String>) -> AppResult<String> {
    let project = LabProject::load(&config)?;
    let loaded = load_scenario(
        &project,
        ScenarioSelection::from_optional_selector(scenario),
    )?;
    Ok(render_markdown_report(ReportInput {
        run: None::<lab_runner::RunReport>,
        scenario: Some(loaded.summary()),
        component_statuses: component_status_lines(),
    }))
}

fn inspect(
    config: PathBuf,
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
) -> AppResult<String> {
    let lab_root = lab_root_from_config(&config);
    let selection = scenario_ref_from_cli(scenario, scenario_path);
    let scenario = match selection {
        ScenarioSelection::Alias(alias) => lab_project::ScenarioRef::BuiltIn { alias },
        ScenarioSelection::Default => lab_project::ScenarioRef::BuiltIn {
            alias: "basic_sensor_rig".to_string(),
        },
        ScenarioSelection::Path(path) => lab_project::ScenarioRef::Path { path },
    };
    let inspection = inspect_scenario(InspectScenarioRequest {
        config: RunnerConfig { lab_root },
        scenario,
    })?;
    Ok(format!(
        "{}: {} sensors, scene {}",
        inspection.name,
        inspection.sensor_count,
        inspection.scene_path.display()
    ))
}

fn validate(dataset: PathBuf) -> AppResult<String> {
    let dataset = resolve_cli_path(dataset);
    let run = validate_dataset_command(ValidateDatasetRequest { dataset })?;
    Ok(run.report.to_text())
}

fn render_one_command(
    config: PathBuf,
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
    out: PathBuf,
    backend: BackendArg,
    overwrite: bool,
) -> AppResult<String> {
    let scenario = required_scenario_ref("render-one", scenario, scenario_path)?;
    let run = render_one(RenderOneRequest {
        config: RunnerConfig {
            lab_root: lab_root_from_config(&config),
        },
        scenario,
        out: resolve_cli_path(out),
        backend: backend.into(),
        overwrite,
    })?;
    Ok(run.command_report.to_text())
}

fn dataset_command(
    config: PathBuf,
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
    frames: u32,
    out: PathBuf,
    backend: BackendArg,
    overwrite: bool,
) -> AppResult<String> {
    let scenario = required_scenario_ref("dataset", scenario, scenario_path)?;
    let run = generate_dataset(DatasetRequest {
        config: RunnerConfig {
            lab_root: lab_root_from_config(&config),
        },
        scenario,
        frames,
        out: resolve_cli_path(out),
        backend: backend.into(),
        overwrite,
    })?;
    Ok(run.command_report.to_text())
}

fn project_command(command: ProjectCommand) -> AppResult<String> {
    match command {
        ProjectCommand::Inspect { project } => project_inspect(project),
        ProjectCommand::ListJobs { project } => project_list_jobs(project),
        ProjectCommand::DryRun {
            project,
            backend,
            run_id,
            overwrite,
        } => project_dry_run(project, backend, run_id, overwrite),
        ProjectCommand::Run {
            project,
            backend,
            run_id,
            overwrite,
            continue_on_error,
        } => project_run(project, backend, run_id, overwrite, continue_on_error),
        ProjectCommand::Preview {
            project,
            scenario,
            backend,
            mode,
            frames,
            width,
            height,
            dry_run,
        } => project_preview(
            project, scenario, backend, mode, frames, width, height, dry_run,
        ),
        ProjectCommand::MaterializeScenario {
            project,
            scenario,
            robot,
            out,
            overwrite,
            dry_run,
            metadata_out,
        } => project_materialize_scenario(
            project,
            scenario,
            robot,
            out,
            overwrite,
            dry_run,
            metadata_out,
        ),
    }
}

fn project_inspect(project: PathBuf) -> AppResult<String> {
    let project = LabProject::load(project)?;
    let robots = robot_summaries(&project)?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", project.name())?;
    writeln!(&mut output, "backend: {}", project.runtime.backend.label())?;
    writeln!(
        &mut output,
        "output root: {}",
        project.output_root().display()
    )?;
    writeln!(&mut output, "scenarios: {}", project.scenarios.len())?;
    writeln!(&mut output, "jobs: {}", project.ordered_jobs().len())?;
    writeln!(&mut output, "robots: {}", robots.len())?;
    if let Some(default_robot) = &project.default_robot {
        writeln!(&mut output, "default robot: {default_robot}")?;
    }
    if let Some(default_output) = &project.materialization.default_output {
        writeln!(
            &mut output,
            "materialization default output: {}",
            project.resolve_project_path(default_output).display()
        )?;
    }
    for robot in &robots {
        write_robot_summary(&mut output, robot)?;
    }
    Ok(output)
}

fn project_list_jobs(project: PathBuf) -> AppResult<String> {
    let project = LabProject::load(project)?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", project.name())?;
    for (index, job) in project.ordered_jobs().iter().enumerate() {
        writeln!(&mut output, "{index:03}: {} {}", job.kind(), job.name())?;
    }
    Ok(output)
}

fn project_dry_run(
    project: PathBuf,
    backend: Option<BackendArg>,
    run_id: Option<String>,
    overwrite: bool,
) -> AppResult<String> {
    let project = LabProject::load(project)?;
    let plan = dry_run_project(ProjectDryRunRequest {
        project,
        backend_override: backend.map(BackendPreference::from),
        run_id,
        overwrite,
    })?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", plan.project_name)?;
    writeln!(&mut output, "backend: {}", plan.backend.label())?;
    writeln!(&mut output, "run id: {}", plan.run_id)?;
    writeln!(&mut output, "output root: {}", plan.output_root.display())?;
    for robot in &plan.robots {
        write_robot_summary(&mut output, robot)?;
    }
    for job in plan.jobs {
        writeln!(
            &mut output,
            "{:03}: {} {} -> {}{}",
            job.index,
            job.kind,
            job.name,
            job.output_dir.display(),
            if job.overwrite_required {
                " (overwrite required)"
            } else if job.output_exists {
                " (exists)"
            } else {
                ""
            }
        )?;
        if let Some(scenario) = job.scenario {
            writeln!(&mut output, "  scenario: {scenario:?}")?;
        }
    }
    Ok(output)
}

fn project_run(
    project: PathBuf,
    backend: Option<BackendArg>,
    run_id: Option<String>,
    overwrite: bool,
    continue_on_error: bool,
) -> AppResult<String> {
    let report = run_project(ProjectRunRequest {
        project: LabProject::load(project)?,
        backend_override: backend.map(BackendPreference::from),
        run_id,
        overwrite,
        continue_on_error,
    })?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", report.project_name)?;
    writeln!(&mut output, "backend: {}", report.backend)?;
    writeln!(&mut output, "status: {}", report.status.as_str())?;
    for robot in &report.robots {
        write_robot_summary(&mut output, robot)?;
    }
    writeln!(
        &mut output,
        "run report: {}",
        report.output_root.join("run_report.json").display()
    )?;
    for job in report.jobs {
        writeln!(
            &mut output,
            "{:03}: {} {} {}",
            job.index, job.kind, job.name, job.status
        )?;
    }
    Ok(output)
}

fn project_materialize_scenario(
    project_path: PathBuf,
    scenario: Option<String>,
    robot: Option<String>,
    out: Option<PathBuf>,
    overwrite: bool,
    dry_run: bool,
    metadata_out: Option<PathBuf>,
) -> AppResult<String> {
    let project = LabProject::load(&project_path)?;
    let run = materialize_scenario(MaterializeScenarioRequest {
        project,
        source_project: resolve_cli_path(project_path),
        scenario,
        robot,
        out: out.map(resolve_cli_path),
        overwrite,
        dry_run,
        metadata_out: metadata_out.map(resolve_cli_path),
    })?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", run.project_name)?;
    if let Some(alias) = &run.source_scenario_alias {
        writeln!(&mut output, "source scenario: {alias}")?;
    } else {
        writeln!(
            &mut output,
            "source scenario: {}",
            run.source_scenario_path.display()
        )?;
    }
    writeln!(
        &mut output,
        "source scenario path: {}",
        run.source_scenario_path.display()
    )?;
    writeln!(&mut output, "robot: {}", run.robot_name)?;
    writeln!(&mut output, "rig: {}", run.rig_name)?;
    writeln!(&mut output, "sensors materialized: {}", run.sensor_count)?;
    writeln!(&mut output, "output: {}", run.output_path.display())?;
    if run.dry_run {
        writeln!(&mut output, "dry-run: true")?;
    } else if let Some(report_path) = &run.report_path {
        writeln!(&mut output, "report: {}", report_path.display())?;
    }
    Ok(output)
}

fn robot_command(command: RobotCommand) -> AppResult<String> {
    match command {
        RobotCommand::List { project } => robot_list(project),
        RobotCommand::Inspect { project, robot } => robot_inspect(project, robot),
    }
}

fn robot_list(project: PathBuf) -> AppResult<String> {
    let project = LabProject::load(project)?;
    let robots = robot_summaries(&project)?;
    let mut output = String::new();
    writeln!(&mut output, "project: {}", project.name())?;
    writeln!(&mut output, "robots: {}", robots.len())?;
    for robot in &robots {
        writeln!(
            &mut output,
            "robot: {} {} ({})",
            robot.name, robot.kind, robot.sensor_rig
        )?;
    }
    Ok(output)
}

fn robot_inspect(project: PathBuf, robot_name: String) -> AppResult<String> {
    let project = LabProject::load(project)?;
    let robot = inspect_robot(&project, &robot_name)?;
    let mut output = String::new();
    write_robot_summary(&mut output, &robot)?;
    Ok(output)
}

fn write_robot_summary(output: &mut String, robot: &lab_report::RobotSummary) -> AppResult<()> {
    writeln!(output, "robot: {} {}", robot.name, robot.kind)?;
    writeln!(output, "sensor rig: {}", robot.sensor_rig)?;
    for sensor in &robot.mounted_sensors {
        writeln!(
            output,
            "mounted sensor: {} {}",
            sensor.name, sensor.sensor_type
        )?;
    }
    Ok(())
}

fn preview_command(
    config: PathBuf,
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
    backend: BackendArg,
    mode: PreviewModeArg,
    frames: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    dry_run: bool,
) -> AppResult<String> {
    let scenario = preview_scenario_ref(scenario, scenario_path)?;
    let run = run_preview(PreviewRequest {
        config: RunnerConfig {
            lab_root: lab_root_from_config(&config),
        },
        scenario,
        backend: backend.into(),
        mode: mode.into(),
        frames,
        width,
        height,
        dry_run,
    })?;
    Ok(preview_run_text(&run))
}

fn project_preview(
    project: PathBuf,
    scenario: Option<String>,
    backend: Option<BackendArg>,
    mode: Option<PreviewModeArg>,
    frames: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    dry_run: bool,
) -> AppResult<String> {
    let run = run_project_preview(ProjectPreviewRequest {
        project: LabProject::load(project)?,
        scenario,
        backend_override: backend.map(BackendPreference::from),
        mode_override: mode.map(lab_runner::PreviewMode::from),
        frames,
        width,
        height,
        dry_run,
    })?;
    Ok(preview_run_text(&run))
}

fn preview_scenario_ref(
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
) -> AppResult<lab_project::ScenarioRef> {
    required_scenario_ref("preview", scenario, scenario_path)
}

fn required_scenario_ref(
    command: &str,
    scenario: Option<String>,
    scenario_path: Option<PathBuf>,
) -> AppResult<lab_project::ScenarioRef> {
    match scenario_ref_from_cli(scenario, scenario_path) {
        ScenarioSelection::Alias(alias) => Ok(lab_project::ScenarioRef::BuiltIn { alias }),
        ScenarioSelection::Path(path) => Ok(lab_project::ScenarioRef::Path { path }),
        ScenarioSelection::Default => {
            Err(format!("{command} requires --scenario <alias> or --scenario-path <path>").into())
        }
    }
}

fn preview_run_text(run: &lab_runner::PreviewRun) -> String {
    let mut output = String::new();
    let status = if run.plan.dry_run {
        "dry-run"
    } else {
        "launched"
    };
    let _ = writeln!(&mut output, "preview: {status}");
    let _ = writeln!(&mut output, "backend: {}", run.plan.backend.label());
    let _ = writeln!(&mut output, "mode: {}", run.plan.mode.label());
    let _ = writeln!(
        &mut output,
        "scenario: {}",
        run.plan.scenario_path.display()
    );
    if let Some(frames) = run.plan.frames {
        let _ = writeln!(&mut output, "frames: {frames}");
    }
    if let Some(width) = run.plan.width {
        let _ = writeln!(&mut output, "width: {width}");
    }
    if let Some(height) = run.plan.height {
        let _ = writeln!(&mut output, "height: {height}");
    }
    for robot in &run.plan.robots {
        let _ = write_robot_summary(&mut output, robot);
    }
    if let Some(command) = &run.plan.command {
        let _ = writeln!(&mut output, "command: {}", command.display_command());
    } else {
        let _ = writeln!(
            &mut output,
            "message: live preview currently requires --backend rocm"
        );
    }
    if let Some(report_path) = &run.report_path {
        let _ = writeln!(&mut output, "report: {}", report_path.display());
    } else if let Some(report_path) = &run.plan.report_path {
        let _ = writeln!(&mut output, "planned report: {}", report_path.display());
    }
    if let Some(exit_status) = &run.exit_status {
        let _ = writeln!(&mut output, "exit_status: {exit_status}");
    }
    output
}

fn component_status_lines() -> Vec<(String, String)> {
    let ui = ui_placeholder_status();
    let ros2 = ros2_placeholder_status();
    vec![(ui.component, ui.status), (ros2.component, ros2.status)]
}

fn resolve_cli_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn lab_root_from_config(config: &std::path::Path) -> PathBuf {
    let parent = config
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if parent.file_name().and_then(|name| name.to_str()) == Some("projects")
        && parent
            .parent()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            == Some("examples")
    {
        return parent
            .parent()
            .and_then(|path| path.parent())
            .map(PathBuf::from)
            .unwrap_or(parent);
    }
    parent
}
