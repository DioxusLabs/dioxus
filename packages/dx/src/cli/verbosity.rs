use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Clone, Debug, Default)]
pub struct Verbosity {
    /// Use verbose output [default: false]
    #[clap(long, global = true)]
    pub(crate) verbose: bool,

    /// Use trace output [default: false]
    #[clap(long, global = true)]
    pub(crate) trace: bool,

    /// Output logs in JSON format
    #[clap(long, global = true)]
    pub(crate) json_output: bool,

    /// Hide the expanded command in Cargo process failures, keeping the exit status
    #[clap(long, global = true, help_heading = "Logging Options")]
    pub(crate) hide_cargo_command: bool,

    /// Write *all* logs to a file
    #[clap(long, global = true, help_heading = "Logging Options")]
    pub(crate) log_to_file: Option<PathBuf>,

    /// Assert that `Cargo.lock` will remain unchanged
    #[clap(long, global = true, help_heading = "Manifest Options")]
    pub(crate) locked: bool,

    /// Run without accessing the network
    #[clap(long, global = true, help_heading = "Manifest Options")]
    pub(crate) offline: bool,

    /// Equivalent to specifying both --locked and --offline
    #[clap(long, global = true, help_heading = "Manifest Options")]
    pub(crate) frozen: bool,
}

impl Verbosity {
    pub(crate) fn format_cargo_error(&self, line: String) -> String {
        if self.hide_cargo_command
            && let Some((message, command)) = line.split_once(": `")
            && message.trim_start() == "process didn't exit successfully"
            && let Some((_, status)) = command.rsplit_once('`')
        {
            return format!("{message}{status}");
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_cargo_command_preserves_diagnostics_and_status() {
        let failure =
            "  process didn't exit successfully: `rustc --crate-name demo` (exit status: 1)";
        let default = Verbosity::parse_from(["dx"]);
        assert_eq!(default.format_cargo_error(failure.into()), failure);

        let compact = Verbosity::parse_from(["dx", "--hide-cargo-command"]);
        assert_eq!(
            compact.format_cargo_error(failure.into()),
            "  process didn't exit successfully (exit status: 1)"
        );
        let diagnostic = "error: could not compile `demo` due to 1 previous error";
        assert_eq!(compact.format_cargo_error(diagnostic.into()), diagnostic);
    }
}
