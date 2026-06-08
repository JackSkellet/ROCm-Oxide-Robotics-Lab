//! CLI parsing and command dispatch for the robotics lab app.

use clap::{Args, Parser, Subcommand, ValueEnum};
use lab_project::LabProject;
use lab_report::{ReportInput, render_markdown_report};
use lab_ros2_placeholder::ros2_placeholder_status;
use lab_runner::{
    BackendPreference, DatasetRequest, InspectScenarioRequest, RenderOneRequest, RunRequest,
    RunnerConfig, ValidateDatasetRequest, doctor, generate_dataset, inspect_scenario, render_one,
    run_lab_scenario, validate_dataset as validate_dataset_command,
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
    #[command(name = "render-one")]
    RenderOne {
        #[arg(long)]
        scenario: String,
        #[arg(short = 'o', long = "out", alias = "output")]
        out: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
    Dataset {
        #[arg(long)]
        scenario: String,
        #[arg(long)]
        frames: u32,
        #[arg(short = 'o', long = "out", alias = "output")]
        out: PathBuf,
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
        Command::RenderOne {
            scenario,
            out,
            overwrite,
        } => render_one_command(cli.config, scenario, out, overwrite),
        Command::Dataset {
            scenario,
            frames,
            out,
            overwrite,
        } => dataset_command(cli.config, scenario, frames, out, overwrite),
        Command::Validate { dataset } => validate(dataset),
        Command::UiStatus => {
            let status = ui_placeholder_status();
            Ok(format!("{}: {}", status.component, status.status))
        }
        Command::Ros2Status => {
            let status = ros2_placeholder_status();
            Ok(format!("{}: {}", status.component, status.status))
        }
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
    scenario: String,
    out: PathBuf,
    overwrite: bool,
) -> AppResult<String> {
    let run = render_one(RenderOneRequest {
        config: RunnerConfig {
            lab_root: lab_root_from_config(&config),
        },
        scenario: lab_project::ScenarioRef::BuiltIn { alias: scenario },
        out: resolve_cli_path(out),
        overwrite,
    })?;
    Ok(run.command_report.to_text())
}

fn dataset_command(
    config: PathBuf,
    scenario: String,
    frames: u32,
    out: PathBuf,
    overwrite: bool,
) -> AppResult<String> {
    let run = generate_dataset(DatasetRequest {
        config: RunnerConfig {
            lab_root: lab_root_from_config(&config),
        },
        scenario: lab_project::ScenarioRef::BuiltIn { alias: scenario },
        frames,
        out: resolve_cli_path(out),
        overwrite,
    })?;
    Ok(run.command_report.to_text())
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
