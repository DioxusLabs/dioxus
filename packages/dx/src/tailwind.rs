use crate::{CliSettings, Result, TraceSrc, Workspace};
use anyhow::{Context, anyhow};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};

#[derive(Debug)]
pub(crate) struct TailwindCli {
    version: String,
}

impl TailwindCli {
    const V3_TAG: &'static str = "v3.4.15";
    const V4_TAG: &'static str = "v4.3.5";

    pub(crate) fn new(version: String) -> Self {
        Self { version }
    }

    pub(crate) async fn run_once(
        manifest_dir: PathBuf,
        input_path: Option<PathBuf>,
        output_path: Option<PathBuf>,
    ) -> Result<()> {
        let Some(tailwind) = Self::autodetect(&manifest_dir, &input_path) else {
            return Ok(());
        };

        if !tailwind.get_binary_path()?.exists() {
            tracing::info!("Installing tailwindcss@{}", tailwind.version);
            tailwind.install_github().await?;
        }

        let output = tailwind
            .run(&manifest_dir, input_path, output_path, false)?
            .wait_with_output()
            .await?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        if !output.status.success() {
            let details = format_tailwind_output(&stdout, &stderr);
            if details.is_empty() {
                return Err(anyhow!(
                    "Tailwind CSS failed with exit status {}",
                    output.status
                ));
            }
            return Err(anyhow!(
                "Tailwind CSS failed ({}):\n{}",
                output.status,
                details
            ));
        }

        if !stderr.trim().is_empty() {
            tracing::debug!("tailwindcss: {}", stderr.trim());
        }

        Ok(())
    }

    pub(crate) fn serve(
        manifest_dir: PathBuf,
        input_path: Option<PathBuf>,
        output_path: Option<PathBuf>,
    ) -> tokio::task::JoinHandle<Result<()>> {
        tokio::spawn(async move {
            let res = Self::serve_inner(manifest_dir, input_path, output_path).await;
            if let Err(err) = &res {
                tracing::error!(dx_src = ?TraceSrc::Dev, "Tailwind CSS watcher failed: {err}");
            }
            res
        })
    }

    async fn serve_inner(
        manifest_dir: PathBuf,
        input_path: Option<PathBuf>,
        output_path: Option<PathBuf>,
    ) -> Result<()> {
        let Some(tailwind) = Self::autodetect(&manifest_dir, &input_path) else {
            return Ok(());
        };

        if !tailwind.get_binary_path()?.exists() {
            tracing::info!("Installing tailwindcss@{}", tailwind.version);
            tailwind.install_github().await?;
        }

        // the tw watcher blocks on stdin, and `.wait()` will drop stdin
        // unfortunately the tw watcher just deadlocks in this case, so we take the stdin manually
        let mut proc = tailwind.run(&manifest_dir, input_path, output_path, true)?;
        let stdin = proc.stdin.take();
        let stdout = proc.stdout.take();
        let stderr = proc.stderr.take();

        let drain_stdout = async {
            if let Some(stdout) = stdout {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        tracing::debug!(dx_src = ?TraceSrc::Dev, "tailwindcss: {line}");
                    }
                }
            }
        };

        let drain_stderr = async {
            if let Some(stderr) = stderr {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if is_tailwind_status_line(&line) {
                        if !line.trim().is_empty() {
                            tracing::debug!(dx_src = ?TraceSrc::Dev, "tailwindcss: {line}");
                        }
                    } else {
                        tracing::error!(dx_src = ?TraceSrc::Dev, "tailwindcss: {line}");
                    }
                }
            }
        };

        let (_, _, status) = tokio::join!(drain_stdout, drain_stderr, proc.wait());
        drop(stdin);

        let status = status?;
        if !status.success() {
            return Err(anyhow!("Tailwind CSS watcher exited with {status}"));
        }

        Ok(())
    }

    /// Use the correct tailwind version based on the manifest directory.
    ///
    /// - If `tailwind.config.js` or `tailwind.config.ts` exists, use v3.
    /// - If `tailwind.css` exists, use v4.
    ///
    /// Note that v3 still uses the tailwind.css file, but usually the accompanying js file indicates
    /// that the project is using v3.
    pub(crate) fn autodetect(manifest_dir: &Path, input_path: &Option<PathBuf>) -> Option<Self> {
        let dir = input_path
            .as_ref()
            .map(|p| manifest_dir.join(p))
            .and_then(|p| p.parent().map(|parent| parent.to_path_buf()))
            .unwrap_or(manifest_dir.to_path_buf());

        if dir.join("tailwind.config.js").exists() || dir.join("tailwind.config.ts").exists() {
            return Some(Self::v3());
        }

        if input_path
            .as_ref()
            .map(|p| manifest_dir.join(p).exists())
            .unwrap_or_else(|| manifest_dir.join("tailwind.css").exists())
        {
            return Some(Self::v4());
        }

        None
    }

    pub(crate) fn v4() -> Self {
        Self::new(Self::V4_TAG.to_string())
    }

    pub(crate) fn v3() -> Self {
        Self::new(Self::V3_TAG.to_string())
    }

    pub(crate) fn run(
        &self,
        manifest_dir: &Path,
        input_path: Option<PathBuf>,
        output_path: Option<PathBuf>,
        watch: bool,
    ) -> Result<tokio::process::Child> {
        let binary_path = self.get_binary_path()?;

        let input_path = input_path.unwrap_or_else(|| manifest_dir.join("tailwind.css"));
        let output_path =
            output_path.unwrap_or_else(|| manifest_dir.join("assets").join("tailwind.css"));

        if !output_path.exists() {
            std::fs::create_dir_all(output_path.parent().unwrap())
                .context("failed to create tailwindcss output directory")?;
        }

        tracing::debug!("Spawning tailwindcss@{} with args: {:?}", self.version, {
            let mut args = vec![
                binary_path.to_string_lossy().to_string(),
                "--input".to_string(),
                input_path.to_string_lossy().to_string(),
                "--output".to_string(),
                output_path.to_string_lossy().to_string(),
            ];
            if watch {
                args.push("--watch".to_string());
            }
            args
        });

        let mut cmd = Command::new(binary_path);
        let proc = cmd
            .arg("--input")
            .arg(input_path)
            .arg("--output")
            .arg(output_path)
            .args(watch.then_some("--watch"))
            .current_dir(manifest_dir)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        Ok(proc)
    }

    pub fn get_binary_path(&self) -> anyhow::Result<PathBuf> {
        if CliSettings::prefer_no_downloads() {
            which::which("tailwindcss").map_err(|_| anyhow!("Missing tailwindcss@{}", self.version))
        } else {
            let installed_name = self.installed_bin_name();
            let install_dir = self.install_dir()?;
            Ok(install_dir.join(installed_name))
        }
    }

    fn installed_bin_name(&self) -> &'static str {
        if cfg!(windows) {
            "tailwindcss.exe"
        } else {
            "tailwindcss"
        }
    }

    async fn install_github(&self) -> anyhow::Result<()> {
        tracing::debug!(
            "Attempting to install tailwindcss@{} from GitHub",
            self.version
        );

        let url = self.git_install_url().ok_or_else(|| {
            anyhow!(
                "no available GitHub binary for tailwindcss@{}",
                self.version
            )
        })?;

        // Get the final binary location.
        let binary_path = self.get_binary_path()?;

        // Download then extract tailwindcss.
        let bytes = crate::http_client::client()
            .get(url)
            .send()
            .await?
            .bytes()
            .await?;

        std::fs::create_dir_all(binary_path.parent().unwrap())
            .context("failed to create tailwindcss directory")?;

        std::fs::write(&binary_path, &bytes).context("failed to write tailwindcss binary")?;

        // Make the binary executable.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = binary_path.metadata()?.permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&binary_path, perms)?;
        }

        Ok(())
    }

    fn downloaded_bin_name(&self) -> Option<String> {
        let platform = match target_lexicon::HOST.operating_system {
            target_lexicon::OperatingSystem::Linux => "linux",
            target_lexicon::OperatingSystem::Darwin(_) => "macos",
            target_lexicon::OperatingSystem::Windows => "windows",
            _ => return None,
        };

        let arch = match target_lexicon::HOST.architecture {
            target_lexicon::Architecture::X86_64 if platform == "windows" => "x64.exe",
            target_lexicon::Architecture::X86_64 => "x64",
            // you would think this would be arm64.exe, but tailwind doesn't distribute arm64 binaries
            target_lexicon::Architecture::Aarch64(_) if platform == "windows" => "x64.exe",
            target_lexicon::Architecture::Aarch64(_) => "arm64",
            _ => return None,
        };

        Some(format!("tailwindcss-{platform}-{arch}"))
    }

    fn install_dir(&self) -> Result<PathBuf> {
        Ok(Workspace::tools_dir().join(format!("tailwindcss-{}", self.version)))
    }

    fn git_install_url(&self) -> Option<String> {
        // eg:
        //
        // https://github.com/tailwindlabs/tailwindcss/releases/download/v4.3.5/tailwindcss-linux-arm64
        //
        // tailwindcss-linux-arm64
        // tailwindcss-linux-x64
        // tailwindcss-macos-arm64
        // tailwindcss-macos-x64
        // tailwindcss-windows-x64.exe
        // tailwindcss-linux-arm64-musl
        // tailwindcss-linux-x64-musl
        Some(format!(
            "https://github.com/tailwindlabs/tailwindcss/releases/download/{}/{}",
            self.version,
            self.downloaded_bin_name()?
        ))
    }
}

fn format_tailwind_output(stdout: &str, stderr: &str) -> String {
    match (stdout.trim(), stderr.trim()) {
        ("", "") => String::new(),
        ("", err) => err.to_string(),
        (out, "") => out.to_string(),
        (out, err) => format!("{err}\n{out}"),
    }
}

fn is_tailwind_status_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty()
        || trimmed.starts_with("≈ tailwindcss")
        || trimmed.starts_with("Done in ")
        || trimmed == "Rebuilding..."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_tailwind_output_prefers_stderr_and_skips_empty() {
        assert_eq!(format_tailwind_output("", ""), "");
        assert_eq!(format_tailwind_output("  \n", "  \n"), "");
        assert_eq!(
            format_tailwind_output("", " Error: bad css \n"),
            "Error: bad css"
        );
        assert_eq!(format_tailwind_output("out\n", ""), "out");
        assert_eq!(format_tailwind_output("out\n", "err\n"), "err\nout");
    }

    #[test]
    fn is_tailwind_status_line_classifies_banner_vs_errors() {
        assert!(is_tailwind_status_line(""));
        assert!(is_tailwind_status_line("   "));
        assert!(is_tailwind_status_line("≈ tailwindcss v4.3.5"));
        assert!(is_tailwind_status_line("Done in 67ms"));
        assert!(is_tailwind_status_line("Rebuilding..."));

        assert!(!is_tailwind_status_line("\x1b[31mError:\x1b[39m"));
        assert!(!is_tailwind_status_line(
            "│ Error: Cannot apply unknown utility class `nonexistent-utility`"
        ));
        assert!(!is_tailwind_status_line(
            "CssSyntaxError: tailwind.css:2:1: Missing closing }"
        ));
    }
}
