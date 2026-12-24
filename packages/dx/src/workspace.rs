use crate::Result;
use crate::styles::GLOW_STYLE;
use crate::{AndroidTools, config::DioxusConfig};
use crate::{CliSettings, Verbosity};
use anyhow::{Context, bail};
use ignore::gitignore::Gitignore;
use krates::{Cmd, Krates, NodeId};
use krates::{KrateDetails, LockOptions, semver::Version};
use std::sync::Arc;
use std::{collections::HashSet, path::Path};
use std::{path::PathBuf, time::Duration};
use target_lexicon::Triple;
use tokio::process::Command;

pub struct Workspace {
    pub(crate) krates: Krates,
    /// Absolute directory of an explicit --manifest-path, independent of the selected package.
    pub(crate) manifest_dir: Option<krates::Utf8PathBuf>,
    default_package: Option<NodeId>,
    /// Cargo's target dir, as reported by `cargo metadata`.
    pub(crate) target_dir: PathBuf,
    /// Where cargo keeps intermediate artifacts (fingerprints, deps). This is the target dir
    /// unless `build.build-dir` is configured.
    pub(crate) build_dir: PathBuf,
    pub(crate) settings: CliSettings,
    pub(crate) wasm_opt: Option<PathBuf>,
    pub(crate) sysroot: PathBuf,
    pub(crate) rustc_version: String,
    pub(crate) ignore: Gitignore,
    pub(crate) cargo_toml: cargo_toml::Manifest,
    pub(crate) android_tools: Option<Arc<AndroidTools>>,
}

/// Cargo's build dir from `cargo metadata`, falling back to the target dir for cargo versions
/// that don't report one.
fn cargo_build_dir(metadata: &krates::cm::Metadata) -> PathBuf {
    metadata
        .build_directory
        .as_ref()
        .unwrap_or(&metadata.target_directory)
        .as_std_path()
        .to_path_buf()
}

fn default_package(
    metadata: &krates::cm::Metadata,
    manifest: &cargo_toml::Manifest,
) -> Option<krates::Kid> {
    // Cargo resolves the nearest manifest even when invoked from a subdirectory.
    let current = metadata.root_package();
    if let Some(pkg) = current {
        if pkg.manifest_path.parent() != Some(metadata.workspace_root.as_path()) {
            return Some(pkg.id.clone().into());
        }
    }

    // Cargo expands globs and preserves default-member order. Without explicit defaults
    // it lists every member of a virtual workspace, where dx requires --package.
    if manifest
        .workspace
        .as_ref()
        .is_some_and(|ws| !ws.default_members.is_empty())
    {
        for id in metadata.workspace_default_members.0.iter().flatten() {
            if metadata[id]
                .targets
                .iter()
                .any(|t| t.kind.contains(&krates::cm::TargetKind::Bin))
            {
                return Some(id.clone().into());
            }
        }
    }

    current.map(|pkg| pkg.id.clone().into())
}

fn has_dioxus_version_mismatch(dx: &Version, dioxus_versions: &[Version]) -> bool {
    let dx_version = (dx.major, dx.minor, &dx.build);
    let versions = dioxus_versions.iter().map(|v| (v.major, v.minor, &v.build));

    versions.clone().min().is_some_and(|min| dx_version < min)
        || versions.max().is_some_and(|max| dx_version > max)
        || dioxus_versions.iter().any(|v| v.pre != dx.pre)
}

/// Process-wide cache of the loaded workspace. `Workspace::current()` populates this on first
/// call; `Workspace::reload()` clears and repopulates it after `cargo metadata` could have gone
/// stale (e.g. user-edited `Cargo.toml` triggers a full rebuild).
static WORKSPACE_CACHE: tokio::sync::Mutex<Option<Arc<Workspace>>> =
    tokio::sync::Mutex::const_new(None);

impl Workspace {
    /// Load the workspace from the explicit manifest or the current directory.
    pub async fn current() -> Result<Arc<Workspace>> {
        // Lock the workspace to prevent multiple threads from loading it at the same time
        // If loading the workspace failed the first time, it won't be set and therefore permeate an error.
        let mut lock = WORKSPACE_CACHE.lock().await;
        if let Some(ws) = lock.as_ref() {
            return Ok(ws.clone());
        }

        let options = crate::logging::VERBOSITY.get().unwrap();
        let workspace = Arc::new(Self::load(options, &std::env::current_dir()?).await?);
        lock.replace(workspace.clone());
        Ok(workspace)
    }

    async fn load(options: &Verbosity, cwd: &Path) -> Result<Self> {
        let mut cmd = Cmd::new();
        let lock_options = LockOptions {
            frozen: options.frozen,
            locked: options.locked,
            offline: options.offline,
        };
        cmd.lock_opts(lock_options);
        let manifest_dir = if let Some(path) = &options.manifest_path {
            let path = cwd.join(path);
            // krates::Cmd always substitutes "Cargo.toml" for the supplied file name.
            if !path.ends_with("Cargo.toml") || !path.is_file() {
                bail!(
                    "--manifest-path must point to a Cargo.toml file: {}",
                    path.display()
                );
            }
            let dir = dunce::canonicalize(path.parent().context("Missing manifest directory")?)?;
            let dir = krates::Utf8PathBuf::from_path_buf(dir)
                .map_err(|path| anyhow::anyhow!("Non-UTF-8 manifest path: {}", path.display()))?;
            cmd.manifest_path(dir.join("Cargo.toml"));
            Some(dir)
        } else {
            cmd.current_dir(cwd);
            None
        };
        let dir = manifest_dir.as_ref().map_or(cwd, |p| p.as_std_path());

        let krates_future = tokio::task::spawn_blocking(move || -> Result<_> {
            let metadata = krates::cm::MetadataCommand::from(cmd).exec()?;
            let target_dir = metadata.target_directory.as_std_path().to_path_buf();
            let build_dir = cargo_build_dir(&metadata);
            let cargo_toml = crate::cargo_toml::load_manifest_from_path(
                metadata.workspace_root.join("Cargo.toml").as_std_path(),
            )
            .context("Failed to load Cargo.toml")?;
            let default_id = default_package(&metadata, &cargo_toml);

            let mut builder = krates::Builder::new();
            builder.workspace(true);
            let krates: Krates = builder.build_with_metadata(metadata, |_| {})?;
            let default_package = default_id.and_then(|id| krates.nid_for_kid(&id));

            if !lock_options.offline {
                if let Ok(res) = std::env::var("SIMULATE_SLOW_NETWORK") {
                    std::thread::sleep(Duration::from_secs(res.parse().unwrap_or(5)));
                }
            }

            Ok((krates, default_package, target_dir, build_dir, cargo_toml))
        });

        let spin_future = async move {
            tokio::time::sleep(Duration::from_millis(1000)).await;
            eprintln!("{GLOW_STYLE}warning{GLOW_STYLE:#}: Waiting for cargo-metadata...");
            tokio::time::sleep(Duration::from_millis(2000)).await;
            for x in 1..=100 {
                tokio::time::sleep(Duration::from_millis(2000)).await;
                eprintln!("{GLOW_STYLE}warning{GLOW_STYLE:#}: (Try {x}) Taking a while...");

                if x % 10 == 0 {
                    eprintln!(
                        "{GLOW_STYLE}warning{GLOW_STYLE:#}: maybe check your network connection or build lock?"
                    );
                }
            }
        };

        let (krates, default_package, target_dir, build_dir, cargo_toml) = tokio::select! {
            f = krates_future => f??,
            _ = spin_future => bail!("cargo metadata took too long to respond, try again with --offline"),
        };

        let settings = CliSettings::global_or_default();
        let sysroot = Self::get_rustc_sysroot(dir)
            .await
            .context("Failed to get rustc sysroot")?;
        let rustc_version = Self::get_rustc_version(dir)
            .await
            .context("Failed to get rustc version")?;

        let wasm_opt = which::which("wasm-opt").ok();

        let ignore = Self::workspace_gitignore(krates.workspace_root().as_std_path());

        let android_tools = AndroidTools::current();

        let workspace = Self {
            krates,
            manifest_dir,
            default_package,
            target_dir,
            build_dir,
            settings,
            wasm_opt,
            sysroot: sysroot.into(),
            rustc_version,
            ignore,
            cargo_toml,
            android_tools,
        };

        tracing::debug!(
            r#"Initialized workspace:
               • sysroot: {sysroot}
               • rustc version: {rustc_version}
               • workspace root: {workspace_root}
               • target dir: {target_dir}
               • build dir: {build_dir}
               • dioxus versions: [{dioxus_versions:?}]"#,
            sysroot = workspace.sysroot.display(),
            rustc_version = workspace.rustc_version,
            workspace_root = workspace.workspace_root().display(),
            target_dir = workspace.target_dir.display(),
            build_dir = workspace.build_dir.display(),
            dioxus_versions = workspace
                .dioxus_versions()
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );

        Ok(workspace)
    }

    /// Force a re-read of `cargo metadata` and refresh every cached field on `Workspace`.
    ///
    /// Use this after edits to a `Cargo.toml` that change the dependency graph, profiles,
    /// features, or workspace membership — anything `current()`'s cached view would now
    /// disagree with on disk. Existing `Arc<Workspace>` holders keep their old snapshot;
    /// subsequent `current()` calls (and the returned value here) see the refreshed one.
    ///
    /// Errors propagate normally — a broken `Cargo.toml` mid-edit will fail here, and the
    /// caller is expected to leave the existing `Arc<Workspace>` in place until the user
    /// fixes the file.
    pub async fn reload() -> Result<Arc<Workspace>> {
        WORKSPACE_CACHE.lock().await.take();
        Self::current().await
    }

    pub(crate) fn command_dir(&self) -> &Path {
        self.manifest_dir
            .as_ref()
            .map_or(Path::new("."), |dir| dir.as_std_path())
    }

    pub fn android_tools(&self) -> Result<Arc<AndroidTools>> {
        self
            .android_tools
            .clone()
            .context("Android not installed properly. Please set the `ANDROID_NDK_HOME` environment variable to the root of your NDK installation.")
    }

    pub fn is_release_profile(&self, profile: &str) -> bool {
        // If the profile is "release" or ends with "-release" like the default platform release profiles,
        // always put it in the release category.
        if profile == "release" || profile.ends_with("-release") {
            return true;
        }

        // Check if the profile inherits from release by traversing the `inherits` chain
        let mut current_profile_name = profile;

        // Try to find the current profile in the custom profiles section
        while let Some(profile_settings) = self.cargo_toml.profile.custom.get(current_profile_name)
        {
            // Check what this profile inherits from
            match &profile_settings.inherits {
                // Otherwise, continue checking the profile it inherits from
                Some(inherits_name) => current_profile_name = inherits_name,

                // This profile doesn't explicitly inherit anything, so the chain ends here.
                // Since it didn't lead to "release", return false.
                None => break,
            }

            if current_profile_name == "release" {
                return true;
            }
        }

        false
    }

    pub fn check_dioxus_version_against_cli(&self) {
        let dx_semver = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let dioxus_versions = self.dioxus_versions();

        tracing::trace!("dx version: {}", dx_semver);
        tracing::trace!("dioxus versions: {:?}", dioxus_versions);

        if has_dioxus_version_mismatch(&dx_semver, &dioxus_versions) {
            tracing::error!(
                r#"🚫dx and dioxus versions are incompatible!
                  • dx version: {dx_semver}
                  • dioxus versions: [{}]"#,
                dioxus_versions
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }

    /// Get all the versions of dioxus in the workspace
    pub fn dioxus_versions(&self) -> Vec<Version> {
        let mut versions = HashSet::new();
        for krate in self.krates.krates() {
            if krate.name == "dioxus" {
                versions.insert(krate.version.clone());
            }
        }
        let mut versions = versions.into_iter().collect::<Vec<_>>();
        versions.sort();
        versions
    }

    #[allow(unused)]
    pub fn rust_lld(&self) -> PathBuf {
        self.sysroot
            .join("lib")
            .join("rustlib")
            .join(Triple::host().to_string())
            .join("bin")
            .join("rust-lld")
    }

    /// Return the path to the `cc` compiler
    ///
    /// This is used for the patching system to run the linker.
    /// We could also just use lld given to us by rust itself.
    pub fn cc(&self) -> PathBuf {
        PathBuf::from("cc")
    }

    /// The windows linker
    pub fn lld_link(&self) -> PathBuf {
        self.gcc_ld_dir().join("lld-link")
    }

    pub fn wasm_ld(&self) -> PathBuf {
        self.gcc_ld_dir().join("wasm-ld")
    }

    pub fn select_ranlib() -> Option<PathBuf> {
        // prefer the modern llvm-ranlib if they have it
        which::which("llvm-ranlib")
            .or_else(|_| which::which("ranlib"))
            .ok()
    }

    /// Return the version of the wasm-bindgen crate if it exists
    pub fn wasm_bindgen_version(&self) -> Option<String> {
        self.krates
            .krates_by_name("wasm-bindgen")
            .next()
            .map(|krate| krate.krate.version.to_string())
    }

    // wasm-ld: ./rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin/wasm-ld
    // rust-lld: ./rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin/rust-lld
    fn gcc_ld_dir(&self) -> PathBuf {
        self.sysroot
            .join("lib")
            .join("rustlib")
            .join(Triple::host().to_string())
            .join("bin")
            .join("gcc-ld")
    }

    // wasm-ld: ./rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin/wasm-ld
    // rust-lld: ./rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin/rust-lld
    pub fn rustc_objcopy(&self) -> PathBuf {
        self.sysroot
            .join("lib")
            .join("rustlib")
            .join(Triple::host().to_string())
            .join("bin")
            .join("rust-objcopy")
    }

    // ./rustup/toolchains/nightly-x86_64-unknown-linux-gnu/lib
    pub fn rustc_objcopy_dylib_path(&self) -> PathBuf {
        self.sysroot.join("lib")
    }

    /// Find the "main" package in the workspace. There might not be one!
    pub fn find_main_package(&self, package: Option<String>) -> Result<NodeId> {
        if let Some(package) = package {
            let mut workspace_members = self.krates.workspace_members();
            let found = workspace_members.find_map(|node| {
                if let krates::Node::Krate { id, krate, .. } = node {
                    if krate.name == package {
                        return Some(id);
                    }
                }
                None
            });

            if found.is_none() {
                tracing::error!(
                    "Could not find package {package} in the workspace. Did you forget to add it to the workspace?"
                );
                tracing::error!("Packages in the workspace:");
                for package in self.krates.workspace_members() {
                    if let krates::Node::Krate { krate, .. } = package {
                        tracing::error!("{}", krate.name());
                    }
                }
            }

            let kid = found.ok_or_else(|| anyhow::anyhow!("Failed to find package {package}"))?;

            return Ok(self.krates.nid_for_kid(kid).unwrap());
        };

        self.default_package.with_context(|| {
            let bin_targets = self.krates.workspace_members().filter_map(|node| match node {
                krates::Node::Krate { krate, .. } if krate.targets.iter().any(|t| t.kind.contains(&krates::cm::TargetKind::Bin)) => {
                    Some(format!("- {}", krate.name))
                }
                _ => None,
            }).collect::<Vec<_>>();
            format!("Failed to find binary package to build.\nYou need to either run dx from inside a binary crate or specify a binary package to build with the `--package` flag. Try building again with one of the binary packages in the workspace:\n{}", bin_targets.join("\n"))
        })
    }

    /// Load the Dioxus.toml configuration for a package.
    ///
    /// Optionally accepts a source file path to extract inline configuration from doc comments.
    /// Inline config is merged with the base Dioxus.toml, with inline values taking precedence.
    ///
    /// This allows examples and binaries to embed config in their doc comments:
    /// ```rust,ignore
    /// //! ```dioxus.toml
    /// //! [bundle]
    /// //! identifier = "com.example.app"
    /// //! ```
    /// ```
    pub fn load_dioxus_config(
        &self,
        package: NodeId,
        source_file: Option<&Path>,
    ) -> Result<Option<DioxusConfig>> {
        // Walk up from the cargo.toml to the root of the workspace looking for Dioxus.toml
        let mut current_dir = self.krates[package]
            .manifest_path
            .parent()
            .unwrap()
            .as_std_path()
            .to_path_buf()
            .canonicalize()?;

        let workspace_path = self
            .krates
            .workspace_root()
            .as_std_path()
            .to_path_buf()
            .canonicalize()?;

        let mut dioxus_conf_file = None;
        while current_dir.starts_with(&workspace_path) {
            let config = ["Dioxus.toml", "dioxus.toml"]
                .into_iter()
                .map(|file| current_dir.join(file))
                .find(|path| path.is_file());

            // Try to find Dioxus.toml in the current directory
            if let Some(new_config) = config {
                dioxus_conf_file = Some(new_config.as_path().to_path_buf());
                break;
            }
            // If we can't find it, go up a directory
            current_dir = current_dir
                .parent()
                .context("Failed to find Dioxus.toml")?
                .to_path_buf();
        }

        // Load base config from Dioxus.toml (if it exists)
        let base_config: Option<DioxusConfig> = match &dioxus_conf_file {
            Some(path) => {
                let content = std::fs::read_to_string(path)?;
                Some(toml::from_str(&content).map_err(|err| {
                    anyhow::anyhow!("Failed to parse Dioxus.toml at {path:?}: {err}")
                })?)
            }
            None => None,
        };

        // Extract inline config from source file (if provided)
        let inline_config = source_file.and_then(crate::config::extract_inline_config_from_file);

        // Merge configs: inline overrides base
        match (base_config, inline_config) {
            (Some(base), Some(inline)) => crate::config::merge_with_inline_config(&base, inline)
                .map(Some)
                .map_err(|err| anyhow::anyhow!("Failed to merge inline config: {err}")),
            (Some(base), None) => Ok(Some(base)),
            (None, Some(inline)) => {
                // No Dioxus.toml, but we have inline config - use defaults + inline
                let base = DioxusConfig::default();
                crate::config::merge_with_inline_config(&base, inline)
                    .map(Some)
                    .map_err(|err| anyhow::anyhow!("Failed to merge inline config: {err}"))
            }
            (None, None) => Ok(None),
        }
    }

    /// Create a new gitignore map for this target crate
    ///
    /// todo(jon): this is a bit expensive to build, so maybe we should cache it?
    pub fn workspace_gitignore(workspace_dir: &Path) -> Gitignore {
        let mut ignore_builder = ignore::gitignore::GitignoreBuilder::new(workspace_dir);
        ignore_builder.add(workspace_dir.join(".gitignore"));

        for path in Self::default_ignore_list() {
            ignore_builder
                .add_line(None, path)
                .expect("failed to add path to file excluded");
        }

        ignore_builder.build().unwrap()
    }

    pub fn ignore_for_krate(&self, path: &Path) -> ignore::gitignore::Gitignore {
        let mut ignore_builder = ignore::gitignore::GitignoreBuilder::new(path);
        for path in Self::default_ignore_list() {
            ignore_builder
                .add_line(None, path)
                .expect("failed to add path to file excluded");
        }
        ignore_builder.build().unwrap()
    }

    pub fn default_ignore_list() -> Vec<&'static str> {
        vec![
            ".git",
            ".github",
            ".vscode",
            "target",
            "node_modules",
            "dist",
            "*~",
            ".*",
            "*.lock",
            "*.log",
        ]
    }

    pub(crate) fn workspace_root(&self) -> PathBuf {
        self.krates.workspace_root().as_std_path().to_path_buf()
    }

    /// Returns the root of the crate that the command is run from, without calling `cargo metadata`
    ///
    /// If the command is run from the workspace root, this will return the top-level Cargo.toml
    pub(crate) fn crate_root_from_path() -> Result<PathBuf> {
        /// How many parent folders are searched for a `Cargo.toml`
        const MAX_ANCESTORS: u32 = 10;

        /// Checks if the directory contains `Cargo.toml`
        fn contains_manifest(path: &Path) -> bool {
            std::fs::read_dir(path)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .any(|ent| &ent.file_name() == "Cargo.toml")
                })
                .unwrap_or(false)
        }

        // From the current directory we work our way up, looking for `Cargo.toml`
        std::env::current_dir()
            .ok()
            .and_then(|mut wd| {
                for _ in 0..MAX_ANCESTORS {
                    if contains_manifest(&wd) {
                        return Some(wd);
                    }
                    if !wd.pop() {
                        break;
                    }
                }
                None
            })
            .context("Failed to find directory containing Cargo.toml")
    }

    pub async fn get_xcode_path() -> Option<PathBuf> {
        Command::new("xcode-select")
            .arg("-p")
            .output()
            .await
            .ok()
            .map(|s| String::from_utf8_lossy(&s.stdout).trim().to_string().into())
    }

    async fn rustc_output(dir: &Path, args: &[&str]) -> Result<String> {
        let output = Command::new("rustc")
            .current_dir(dir)
            .args(args)
            .output()
            .await?;
        if !output.status.success() {
            bail!(
                "rustc {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    pub async fn get_rustc_sysroot(dir: &Path) -> Result<String> {
        Self::rustc_output(dir, &["--print", "sysroot"]).await
    }

    pub async fn get_rustc_version(dir: &Path) -> Result<String> {
        Self::rustc_output(dir, &["--version"]).await
    }

    /// Returns the properly canonicalized path to the dx executable, used for linking and wrapping rustc
    pub(crate) fn path_to_dx() -> Result<PathBuf> {
        dunce::canonicalize(std::env::current_exe().context("Failed to find dx")?)
            .context("Failed to find dx")
    }

    /// Returns the path to the dioxus data directory, used to install tools, store configs, and other things
    ///
    /// On macOS, we prefer to not put this dir in Application Support, but rather in the home directory.
    /// On Windows, we prefer to keep it in the home directory so the `dx` install dir matches the install script.
    pub(crate) fn dioxus_data_dir() -> PathBuf {
        static DX_HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        DX_HOME
            .get_or_init(|| {
                if let Some(path) = std::env::var_os("DX_HOME") {
                    return PathBuf::from(path);
                }

                if cfg!(target_os = "macos") || cfg!(target_os = "windows") {
                    dirs::home_dir().unwrap().join(".dx")
                } else {
                    dirs::data_dir()
                        .or_else(dirs::home_dir)
                        .unwrap()
                        .join(".dx")
                }
            })
            .to_path_buf()
    }

    /// The directory where managed tool binaries are installed.
    ///
    /// Layout: `~/.dx/tools/{tool-name}-{version}/`
    pub(crate) fn tools_dir() -> PathBuf {
        Self::dioxus_data_dir().join("tools")
    }

    pub(crate) fn global_settings_file() -> PathBuf {
        Self::dioxus_data_dir().join("settings.toml")
    }

    /// The path where components downloaded from git are cached
    pub(crate) fn component_cache_dir() -> PathBuf {
        Self::dioxus_data_dir().join("components")
    }

    /// Get the path to a specific component in the cache
    pub(crate) fn component_cache_path(git: &str, rev: Option<&str>) -> PathBuf {
        use std::hash::Hasher;

        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(git, &mut hasher);
        if let Some(rev) = rev {
            std::hash::Hash::hash(rev, &mut hasher);
        }
        let hash = hasher.finish();
        Self::component_cache_dir().join(format!("{hash:016x}"))
    }
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("krates", &"..")
            .field("settings", &self.settings)
            .field("rustc_version", &self.rustc_version)
            .field("sysroot", &self.sysroot)
            .field("wasm_opt", &self.wasm_opt)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{Verbosity, Workspace, cargo_build_dir, has_dioxus_version_mismatch};
    use krates::semver::Version;
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn workspace(root: &Path, defaults: &str) {
        fs::create_dir_all(root).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            format!("[workspace]\nmembers = [\"alpha\", \"beta\"]\n{defaults}\n"),
        )
        .unwrap();
        for member in ["alpha", "beta"] {
            let dir = root.join(member);
            fs::create_dir_all(dir.join("src")).unwrap();
            fs::write(
                dir.join("Cargo.toml"),
                format!("[package]\nname = \"{member}\"\nversion = \"0.1.0\"\n"),
            )
            .unwrap();
            fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        }
    }

    async fn load(cwd: &Path, manifest_path: Option<PathBuf>) -> Workspace {
        let options = Verbosity {
            manifest_path,
            offline: true,
            ..Default::default()
        };
        Workspace::load(&options, &dunce::canonicalize(cwd).unwrap())
            .await
            .unwrap()
    }

    fn selected(ws: &Workspace, package: Option<&str>) -> String {
        let id = ws.find_main_package(package.map(str::to_owned)).unwrap();
        ws.krates[id].name.to_string()
    }

    #[tokio::test]
    async fn workspace_root_uses_first_binary_default_member() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        workspace(&root, r#"default-members = ["beta", "alpha"]"#);
        let ws = load(&root, None).await;
        assert_eq!(selected(&ws, None), "beta");

        fs::rename(root.join("beta/src/main.rs"), root.join("beta/src/lib.rs")).unwrap();
        let ws = load(temp.path(), Some(root.join("Cargo.toml"))).await;
        assert_eq!(selected(&ws, None), "alpha");
    }

    #[tokio::test]
    async fn subdirectory_resolving_the_workspace_manifest_uses_its_defaults() {
        let temp = tempfile::tempdir().unwrap();
        workspace(temp.path(), r#"default-members = ["alpha"]"#);
        let docs = temp.path().join("docs");
        fs::create_dir(&docs).unwrap();
        let ws = load(&docs, None).await;
        assert_eq!(selected(&ws, None), "alpha");
    }

    #[tokio::test]
    async fn member_directory_wins_over_root_default() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        workspace(
            root,
            "default-members = [\".\"]\n[package]\nname = \"app\"\nversion = \"0.1.0\"",
        );
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        let ws = load(&root.join("beta/src"), None).await;
        assert_eq!(selected(&ws, None), "beta");
    }

    #[tokio::test]
    async fn explicit_member_overrides_defaults_but_not_package() {
        let temp = tempfile::tempdir().unwrap();
        workspace(
            &temp.path().join("project"),
            r#"default-members = ["alpha"]"#,
        );
        let ws = load(temp.path(), Some("project/beta/Cargo.toml".into())).await;
        assert_eq!(selected(&ws, None), "beta");
        assert_eq!(selected(&ws, Some("alpha")), "alpha");
        assert_eq!(
            ws.command_dir(),
            dunce::canonicalize(temp.path().join("project/beta")).unwrap()
        );

        let args = crate::TargetArgs {
            package: Some("alpha".into()),
            platform: crate::Platform::Server,
            ..Default::default()
        };
        let request = crate::BuildRequest::new(&args, ws.into()).await.unwrap();
        let cargo_args = request.cargo_build_arguments(&crate::BuildMode::Base);
        let manifest = cargo_args
            .iter()
            .position(|arg| arg == "--manifest-path")
            .unwrap();
        assert!(Path::new(&cargo_args[manifest + 1]).ends_with("alpha/Cargo.toml"));
    }

    #[tokio::test]
    async fn custom_plist_is_read_from_the_selected_package() {
        let temp = tempfile::tempdir().unwrap();
        workspace(temp.path(), r#"default-members = ["alpha"]"#);
        fs::write(
            temp.path().join("alpha/Dioxus.toml"),
            "[application]\nios_info_plist = \"custom.plist\"",
        )
        .unwrap();
        fs::write(temp.path().join("alpha/custom.plist"), "alpha").unwrap();
        let ws = load(temp.path(), Some("Cargo.toml".into())).await;
        let args = crate::TargetArgs {
            platform: crate::Platform::Server,
            ..Default::default()
        };
        let request = crate::BuildRequest::new(&args, ws.into()).await.unwrap();
        assert_eq!(
            request
                .info_plist_contents(crate::BundleFormat::Ios)
                .unwrap(),
            "alpha"
        );
    }

    #[tokio::test]
    async fn virtual_workspace_without_defaults_requires_package() {
        let temp = tempfile::tempdir().unwrap();
        workspace(temp.path(), "");
        let ws = load(temp.path(), None).await;
        assert!(ws.find_main_package(None).is_err());
    }

    #[tokio::test]
    async fn invalid_manifest_does_not_fall_back_to_neighboring_cargo_toml() {
        let temp = tempfile::tempdir().unwrap();
        workspace(temp.path(), "");
        fs::write(temp.path().join("other.toml"), "").unwrap();
        let options = Verbosity {
            manifest_path: Some("other.toml".into()),
            offline: true,
            ..Default::default()
        };
        assert!(Workspace::load(&options, temp.path()).await.is_err());
    }

    fn metadata(build_directory: Option<&str>) -> krates::cm::Metadata {
        let build_directory = match build_directory {
            Some(dir) => format!(r#""build_directory": "{dir}","#),
            None => String::new(),
        };
        serde_json::from_str(&format!(
            r#"{{
                "packages": [],
                "workspace_members": [],
                "resolve": null,
                "workspace_root": "/workspace",
                "target_directory": "/workspace/target",
                {build_directory}
                "version": 1
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn build_dir_uses_separate_build_directory() {
        assert_eq!(
            cargo_build_dir(&metadata(Some("/cache/build"))),
            PathBuf::from("/cache/build")
        );
    }

    #[test]
    fn build_dir_falls_back_to_target_directory() {
        assert_eq!(
            cargo_build_dir(&metadata(None)),
            PathBuf::from("/workspace/target")
        );
    }

    #[test]
    fn dioxus_version_check_ignores_patch_differences() {
        let dx = Version::parse("0.7.2").unwrap();
        for version in ["0.7.1", "0.7.3"] {
            assert!(!has_dioxus_version_mismatch(
                &dx,
                &[Version::parse(version).unwrap()]
            ));
        }
    }

    #[test]
    fn dioxus_version_check_detects_major_and_minor_mismatches() {
        let dx = Version::parse("0.7.2").unwrap();
        for version in ["0.6.99", "0.8.0", "1.7.2"] {
            assert!(has_dioxus_version_mismatch(
                &dx,
                &[Version::parse(version).unwrap()]
            ));
        }
    }

    #[test]
    fn dioxus_version_check_preserves_prerelease_matching() {
        let dx = Version::parse("0.7.2-alpha.1").unwrap();
        let same_prerelease = Version::parse("0.7.3-alpha.1").unwrap();
        let different_prerelease = Version::parse("0.7.3-alpha.2").unwrap();
        assert!(!has_dioxus_version_mismatch(
            &dx,
            std::slice::from_ref(&same_prerelease)
        ));
        assert!(has_dioxus_version_mismatch(
            &dx,
            &[same_prerelease, different_prerelease]
        ));
    }

    #[test]
    fn dioxus_version_check_preserves_build_metadata_ordering() {
        let dx = Version::parse("0.7.2+build.1").unwrap();
        let version = Version::parse("0.7.2+build.2").unwrap();
        assert!(has_dioxus_version_mismatch(&dx, &[version]));
    }

    #[test]
    fn dioxus_version_check_accepts_empty_workspaces_and_ranges() {
        let dx = Version::parse("0.7.2").unwrap();
        assert!(!has_dioxus_version_mismatch(&dx, &[]));
        assert!(!has_dioxus_version_mismatch(
            &dx,
            &[
                Version::parse("0.6.1").unwrap(),
                Version::parse("0.8.1").unwrap()
            ]
        ));
    }
}
