use super::{
    BuildTools, Commands,
    component::ComponentCommand,
    config::{Config, Setting},
    print::Print,
};
use cargo_generate::Vcs;
use dioxus_cli_telemetry::TelemetryEventData;
use serde_json::json;

/// A trait that emits an anonymous JSON representation of the object, suitable for telemetry.
pub(crate) trait Anonymized {
    fn anonymized(&self) -> serde_json::Value;
}

impl Commands {
    /// Collect the raw arguments passed to the CLI and convert them into a telemetry event.
    ///
    /// This gives some usage information about which commands are being used and how. Especially useful
    /// if a particular session is failing in some way.
    pub(crate) fn to_invoked_event(&self) -> TelemetryEventData {
        let (message, anonymized) = self.command_anonymized();
        let raw_arguments = std::env::args()
            .map(|s| dioxus_cli_telemetry::strip_paths(&s))
            .collect::<Vec<_>>();
        TelemetryEventData::new("cli_invoked", message)
            .with_value("raw_arguments", raw_arguments)
            .with_value("arguments", anonymized)
    }

    /// Returns arguments that we're curious about
    ///
    /// The first return is the message, basically the command name in sequence
    /// The second return is a JSON object with the anonymized arguments as a structured value.
    fn command_anonymized(&self) -> (String, serde_json::Value) {
        match self {
            Commands::New(new) => (
                "new".to_string(),
                json!({
                    "subtemplate": new.subtemplate,
                    "option": new.option,
                    "yes": new.yes,
                    "vcs": new.vcs.map(|v| match v {
                        Vcs::Git => "git",
                        Vcs::None => "none",
                    }),
                }),
            ),
            Commands::Serve(serve) => ("serve".to_string(), serve.anonymized()),
            Commands::Bundle(bundle) => (
                "bundle".to_string(),
                json!({
                    "package_types": bundle.package_types,
                    "out_dir": bundle.out_dir.is_some(),
                }),
            ),
            Commands::Build(build) => ("build".to_string(), build.anonymized()),
            Commands::Run(run) => ("run".to_string(), run.args.anonymized()),
            Commands::Init(cmd) => (
                "new".to_string(),
                json!({
                    "subtemplate": cmd.subtemplate,
                    "option": cmd.option,
                    "yes": cmd.yes,
                    "vcs": cmd.vcs.map(|v| match v {
                        Vcs::Git => "git",
                        Vcs::None => "none",
                    }),
                }),
            ),
            Commands::Doctor(_cmd) => ("doctor".to_string(), json!({})),
            Commands::ShellCompletions(cmd) => (
                "completions".to_string(),
                json!({
                    "shell": cmd.shell.to_string(),
                }),
            ),
            Commands::Translate(cmd) => (
                "translate".to_string(),
                json!({
                    "file": cmd.file.is_some(),
                    "raw": cmd.raw.is_some(),
                    "output": cmd.output.is_some(),
                    "component": cmd.component,
                }),
            ),
            Commands::Autoformat(cmd) => (
                "fmt".to_string(),
                json!({
                    "all_code": cmd.all_code,
                    "check": cmd.check,
                    "raw": cmd.raw.is_some(),
                    "file": cmd.file.is_some(),
                    "split_line_attributes": cmd.split_line_attributes,
                    "package": cmd.package.is_some(),
                }),
            ),
            Commands::Check(cmd) => (
                "check".to_string(),
                json!({
                    "file": cmd.file.is_some(),
                    "build_args": cmd.build_args.anonymized(),
                }),
            ),
            Commands::Config(config) => match config {
                Config::Init { force, .. } => (
                    "config init".to_string(),
                    json!({
                        "force": force,
                    }),
                ),
                Config::FormatPrint {} => ("config format-print".to_string(), json!({})),
                Config::CustomHtml {} => ("config custom-html".to_string(), json!({})),
                Config::Schema { out } => ("config schema".to_string(), json!({ "out": out })),
                Config::Set(setting) => (
                    format!("config set {}", setting),
                    match setting {
                        Setting::AlwaysOpenBrowser { value } => json!({ "value": value }),
                        Setting::AlwaysOnTop { value } => json!({ "value": value }),
                        Setting::WSLFilePollInterval { value } => json!({ "value": value }),
                        Setting::DisableTelemetry { value } => json!({ "value": value }),
                        Setting::PreferredEditor { value } => {
                            json!({ "value": format!("{:?}", value) })
                        }
                    },
                ),
            },
            Commands::SelfUpdate(cmd) => (
                "update".to_string(),
                json!({
                    "nightly": cmd.nightly,
                    "version": cmd.version,
                    "install": cmd.install,
                    "list": cmd.list,
                    "force": cmd.force,
                }),
            ),
            Commands::Tools(tool) => match tool {
                BuildTools::BuildAssets(_build_assets) => ("tools assets".to_string(), json!({})),
                BuildTools::HotpatchTip(_hotpatch_tip) => ("tools hotpatch".to_string(), json!({})),
            },
            Commands::Print(print) => match print {
                Print::ClientArgs(_args) => ("print client-args".to_string(), json!({})),
                Print::ServerArgs(_args) => ("print server-args".to_string(), json!({})),
            },
            Commands::Components(cmd) => match cmd {
                ComponentCommand::Add {
                    component,
                    registry,
                    force,
                } => (
                    "components add".to_string(),
                    json!({
                        "component": component,
                        "registry": registry,
                        "force": force,
                    }),
                ),
                ComponentCommand::Remove {
                    component,
                    registry,
                } => (
                    "components remove".to_string(),
                    json!({
                        "component": component,
                        "registry": registry,
                    }),
                ),
                ComponentCommand::Update { registry } => (
                    "components update".to_string(),
                    json!({
                        "registry": registry,
                    }),
                ),
                ComponentCommand::List { registry } => (
                    "components list".to_string(),
                    json!({
                        "registry": registry,
                    }),
                ),
                ComponentCommand::Clean => ("components clean".to_string(), json!({})),
                ComponentCommand::Schema => ("components schema".to_string(), json!({})),
            },
        }
    }
}
