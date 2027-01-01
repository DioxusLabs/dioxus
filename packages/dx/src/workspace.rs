use crate::CliSettings;
use crate::Result;
use crate::styles::GLOW_STYLE;
use crate::{AndroidTools, config::DioxusConfig};
use anyhow::{Context, bail};
use ignore::gitignore::Gitignore;
use krates::{Cmd, Krates, NodeId};
use krates::{KrateDetails, LockOptions, semver::Version};
use std::sync::Arc;
use std::{collections::HashSet, path::Path};
use std::{path::PathBuf, time::Duration};
use target_lexicon::Triple;
use tokio::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MetadataMode {
    Cargo,
    Prebuilt,
    Mixed,
}

pub struct Workspace {
    pub(crate) krates: Krates,
    mode: MetadataMode,
    locked: Option<LockedVersions>,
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

fn has_dioxus_version_mismatch(dx: &Version, dioxus_versions: &[Version]) -> bool {
    let dx_version = (dx.major, dx.minor, &dx.build);
    let versions = dioxus_versions.iter().map(|v| (v.major, v.minor, &v.build));

    versions.clone().min().is_some_and(|min| dx_version < min)
        || versions.max().is_some_and(|max| dx_version > max)
        || dioxus_versions.iter().any(|v| v.pre != dx.pre)
}

/// Process-wide cache of the loaded workspace. `Workspace::current()` populates this on first
/// call; `Workspace::invalidate()` clears it after `cargo metadata` could have gone
/// stale (e.g. user-edited `Cargo.toml` triggers a full rebuild).
static WORKSPACE_CACHE: tokio::sync::Mutex<Option<Arc<Workspace>>> =
    tokio::sync::Mutex::const_new(None);

impl Workspace {
    /// Load the workspace from the current directory. This is cached and will only be loaded once.
    pub async fn current() -> Result<Arc<Workspace>> {
        Self::load(MetadataMode::Cargo).await
    }

    /// Load the workspace members without resolving their dependencies.
    ///
    /// Prebuilt packages can use Cargo.lock without downloading dependency sources.
    pub async fn current_without_deps() -> Result<Arc<Workspace>> {
        Self::load(MetadataMode::Prebuilt).await
    }

    /// Cargo still needs the dependency graph, but it may omit optional dependencies
    /// that the external builder enabled (for example wasm-bindgen behind `web`).
    pub async fn current_mixed() -> Result<Arc<Workspace>> {
        Self::load(MetadataMode::Mixed).await
    }

    async fn load(mode: MetadataMode) -> Result<Arc<Workspace>> {
        // Lock the workspace to prevent multiple threads from loading it at the same time
        // If loading the workspace failed the first time, it won't be set and therefore permeate an error.
        let mut lock = WORKSPACE_CACHE.lock().await;
        if let Some(ws) = lock.as_ref()
            && ws.mode == mode
        {
            return Ok(ws.clone());
        }

        let krates_future = tokio::task::spawn_blocking(move || {
            let manifest_options = crate::logging::VERBOSITY.get().unwrap();
            let lock_options = LockOptions {
                frozen: manifest_options.frozen,
                locked: manifest_options.locked,
                offline: manifest_options.offline,
            };

            let mut cmd = Cmd::new();
            cmd.lock_opts(lock_options);

            let mut cmd = krates::cm::MetadataCommand::from(cmd);
            if mode == MetadataMode::Prebuilt {
                cmd.no_deps();
            }
            let mut metadata = cmd.exec()?;
            let locked = match mode {
                MetadataMode::Cargo => None,
                MetadataMode::Prebuilt | MetadataMode::Mixed => {
                    Some(LockedVersions::from_metadata(&mut metadata)?)
                }
            };
            let target_dir = metadata.target_directory.as_std_path().to_path_buf();
            let build_dir = cargo_build_dir(&metadata);

            let mut builder = krates::Builder::new();
            builder.workspace(true);
            let res = builder.build_with_metadata(metadata, |_| {})?;

            if !lock_options.offline {
                if let Ok(res) = std::env::var("SIMULATE_SLOW_NETWORK") {
                    std::thread::sleep(Duration::from_secs(res.parse().unwrap_or(5)));
                }
            }

            Ok::<_, anyhow::Error>((res, target_dir, build_dir, locked))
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

        let (krates, target_dir, build_dir, locked) = tokio::select! {
            f = krates_future => f??,
            _ = spin_future => bail!("cargo metadata took too long to respond, try again with --offline"),
        };

        let settings = CliSettings::global_or_default();
        let sysroot = Self::get_rustc_sysroot()
            .await
            .context("Failed to get rustc sysroot")?;
        let rustc_version = Self::get_rustc_version()
            .await
            .context("Failed to get rustc version")?;

        let wasm_opt = which::which("wasm-opt").ok();

        let ignore = Self::workspace_gitignore(krates.workspace_root().as_std_path());

        let cargo_toml = crate::cargo_toml::load_manifest_from_path(
            krates.workspace_root().join("Cargo.toml").as_std_path(),
        )
        .context("Failed to load Cargo.toml")?;

        let android_tools = AndroidTools::current();

        let workspace = Arc::new(Self {
            krates,
            mode,
            locked,
            target_dir,
            build_dir,
            settings,
            wasm_opt,
            sysroot: sysroot.trim().into(),
            rustc_version: rustc_version.trim().into(),
            ignore,
            cargo_toml,
            android_tools,
        });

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

        lock.replace(workspace.clone());

        Ok(workspace)
    }

    /// Re-read metadata in the requested mode on the next load. Existing holders keep
    /// their snapshot if a manifest edit turns out to be invalid.
    pub async fn invalidate() {
        WORKSPACE_CACHE.lock().await.take();
    }

    /// `--no-deps` omits all edges. Mixed builds have a graph but it can still
    /// omit optional dependencies enabled only by the external compiler.
    pub(crate) fn unresolved_local_dependencies(&self, root: NodeId) -> Option<Vec<PathBuf>> {
        (self.mode != MetadataMode::Cargo)
            .then(|| local_dependency_paths(&self.krates, &self.krates[root]))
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

        if self.locked.is_some()
            && dioxus_versions.is_empty()
            && self
                .krates
                .krates()
                .any(|krate| krate.dependencies.iter().any(|dep| dep.name == "dioxus"))
        {
            tracing::warn!(
                "No Dioxus version found in Cargo.lock; cannot check --prebuilt-exe compatibility with dx"
            );
        }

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
        if let Some(locked) = &self.locked {
            versions.extend(locked.dioxus.iter().cloned());
        }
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
    pub fn wasm_bindgen_version(&self) -> Result<Option<String>> {
        if let Some(locked) = &self.locked {
            return locked.wasm_bindgen_version().map(Some);
        }
        Ok(self
            .krates
            .krates_by_name("wasm-bindgen")
            .next()
            .map(|krate| krate.krate.version.to_string()))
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

        // if we have default members specified, try them first
        if let Some(ws) = &self.cargo_toml.workspace {
            for default in &ws.default_members {
                let mut workspace_members = self.krates.workspace_members();
                let default_member_path =
                    std::fs::canonicalize(self.workspace_root().join(default)).unwrap();

                let found = workspace_members.find_map(|node| {
                    if let krates::Node::Krate { id, krate, .. } = node {
                        // Skip this default member if it doesn't have any binary targets
                        if !krate
                            .targets
                            .iter()
                            .any(|t| t.kind.contains(&krates::cm::TargetKind::Bin))
                        {
                            return None;
                        }
                        let member_path =
                            std::fs::canonicalize(krate.manifest_path.parent().unwrap()).unwrap();
                        if member_path == default_member_path {
                            return Some(id);
                        }
                    }
                    None
                });

                if let Some(kid) = found {
                    return Ok(self.krates.nid_for_kid(kid).unwrap());
                }
            }
        }

        // Otherwise find the package that is the closest parent of the current directory
        let current_dir = std::env::current_dir()?;
        let current_dir = current_dir.as_path();

        // Go through each member and find the path that is a parent of the current directory
        let mut closest_parent = None;
        for member in self.krates.workspace_members() {
            if let krates::Node::Krate { id, krate, .. } = member {
                let member_path = krate.manifest_path.parent().unwrap();
                if let Ok(path) = current_dir.strip_prefix(member_path.as_std_path()) {
                    let len = path.components().count();
                    match closest_parent {
                        Some((_, closest_parent_len)) => {
                            if len < closest_parent_len {
                                closest_parent = Some((id, len));
                            }
                        }
                        None => {
                            closest_parent = Some((id, len));
                        }
                    }
                }
            }
        }

        let kid = closest_parent
        .map(|(id, _)| id)
        .with_context(|| {
            let bin_targets = self.krates.workspace_members().filter_map(|krate|match krate {
                krates::Node::Krate { krate, .. } if krate.targets.iter().any(|t| t.kind.contains(&krates::cm::TargetKind::Bin))=> {
                    Some(format!("- {}", krate.name))
                }
                _ => None
            }).collect::<Vec<_>>();
            format!("Failed to find binary package to build.\nYou need to either run dx from inside a binary crate or specify a binary package to build with the `--package` flag. Try building again with one of the binary packages in the workspace:\n{}", bin_targets.join("\n"))
        })?;

        let package = self.krates.nid_for_kid(kid).unwrap();
        Ok(package)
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

    pub async fn get_rustc_sysroot() -> Result<String, anyhow::Error> {
        let sysroot = Command::new("rustc")
            .args(["--print", "sysroot"])
            .output()
            .await
            .map(|out| String::from_utf8(out.stdout).map(|s| s.trim().to_string()))?
            .context("Failed to extract rustc sysroot output")?;
        Ok(sysroot)
    }

    pub async fn get_rustc_version() -> Result<String> {
        let rustc_version = Command::new("rustc")
            .args(["--version"])
            .output()
            .await
            .map(|out| String::from_utf8(out.stdout))?
            .context("Failed to extract rustc version output")?;
        Ok(rustc_version)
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

fn local_dependency_paths(krates: &Krates, root: &krates::Package) -> Vec<PathBuf> {
    fn paths(pkg: &krates::Package) -> impl Iterator<Item = PathBuf> + '_ {
        pkg.dependencies
            .iter()
            .filter_map(|dep| Some(dep.path.as_ref()?.as_std_path().to_owned()))
    }

    let members: std::collections::HashMap<_, _> = krates
        .krates()
        .filter_map(|pkg| Some((pkg.manifest_path.parent()?.as_std_path(), pkg)))
        .collect();
    let mut queue: Vec<_> = paths(root).collect();
    let mut visited = HashSet::new();
    while let Some(dir) = queue.pop() {
        if Some(dir.as_path()) == root.manifest_path.as_std_path().parent()
            || !visited.insert(dir.clone())
        {
            continue;
        }
        if let Some(member) = members.get(dir.as_path()) {
            queue.extend(paths(member));
        } else if let Ok(pkg) = cargo_toml::Manifest::from_path(dir.join("Cargo.toml")) {
            // Non-members are absent from --no-deps. Follow only local manifests;
            // external builds need not have registry or git dependencies installed.
            let deps = [
                &pkg.dependencies,
                &pkg.build_dependencies,
                &pkg.dev_dependencies,
            ];
            let targets = pkg
                .target
                .values()
                .flat_map(|t| [&t.dependencies, &t.build_dependencies, &t.dev_dependencies]);
            queue.extend(
                deps.into_iter()
                    .chain(targets)
                    .flat_map(|set| set.values())
                    .filter_map(|dep| {
                        dunce::canonicalize(dir.join(dep.detail()?.path.as_ref()?)).ok()
                    }),
            );
        }
    }
    visited.into_iter().collect()
}

#[derive(Debug, Default)]
struct LockedVersions {
    dioxus: Vec<Version>,
    wasm_bindgen: Vec<Version>,
}

impl LockedVersions {
    fn from_metadata(metadata: &mut krates::cm::Metadata) -> Result<Self> {
        // --no-deps omits the resolve graph. krates needs a node per workspace member,
        // but locked dependencies must not participate in workspace package selection.
        metadata.resolve.get_or_insert_with(|| krates::cm::Resolve {
            root: None,
            nodes: metadata
                .workspace_members
                .iter()
                .map(|id| krates::cm::Node {
                    id: id.clone(),
                    deps: vec![],
                    dependencies: vec![],
                    features: vec![],
                })
                .collect(),
        });

        #[derive(serde::Deserialize)]
        struct Lockfile {
            package: Vec<Package>,
        }

        #[derive(serde::Deserialize)]
        struct Package {
            name: String,
            version: Version,
        }

        let path = metadata.workspace_root.join("Cargo.lock");
        let mut versions = Self::default();
        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                let lock: Lockfile =
                    toml::from_str(&contents).context("Failed to parse Cargo.lock")?;
                for package in lock.package {
                    match package.name.as_str() {
                        "dioxus" => versions.dioxus.push(package.version),
                        "wasm-bindgen" => versions.wasm_bindgen.push(package.version),
                        _ => {}
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err).with_context(|| format!("Failed to read {path}")),
        }
        versions.wasm_bindgen.sort();
        versions.wasm_bindgen.dedup();
        Ok(versions)
    }

    fn wasm_bindgen_version(&self) -> Result<String> {
        match self.wasm_bindgen.as_slice() {
            [version] => Ok(version.to_string()),
            [] => bail!("--prebuilt-exe for web requires a Cargo.lock with wasm-bindgen"),
            versions => bail!(
                "Cargo.lock has several versions of wasm-bindgen ({}), so dx cannot pick a wasm-bindgen CLI",
                versions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK_HEADER: &str = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["wasm-bindgen", "dioxus"]

[[package]]
name = "dioxus"
version = "0.6.3"
"#;

    fn locked_wasm_bindgen(version: &str) -> String {
        format!(
            r#"
[[package]]
name = "wasm-bindgen"
version = "{version}"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#
        )
    }

    fn krates_without_deps(lockfile: &str) -> Result<(Krates, LockedVersions)> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            r#"
[package]
name = "app"
version = "0.1.0"
edition = "2021"

[dependencies]
wasm-bindgen = "0.2"
dioxus = "0.6"
"#,
        )
        .unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.path().join("Cargo.lock"), lockfile).unwrap();

        let mut cmd = Cmd::new();
        cmd.manifest_path(dir.path().join("Cargo.toml"));
        cmd.lock_opts(LockOptions {
            frozen: false,
            locked: false,
            offline: true,
        });
        let mut metadata = krates::cm::MetadataCommand::from(cmd).no_deps().exec()?;
        let locked = LockedVersions::from_metadata(&mut metadata)?;
        let mut builder = krates::Builder::new();
        builder.workspace(true);
        Ok((builder.build_with_metadata(metadata, |_| {})?, locked))
    }

    #[test]
    fn workspace_without_deps_reads_wasm_bindgen_from_the_lockfile() {
        let lockfile = format!("{LOCK_HEADER}{}", locked_wasm_bindgen("0.2.100"));
        let (krates, locked) = krates_without_deps(&lockfile).unwrap();

        assert!(krates.workspace_members().any(
            |member| matches!(member, krates::Node::Krate { krate, .. } if krate.name == "app")
        ));

        assert_eq!(krates.workspace_members().count(), 1);
        assert_eq!(locked.wasm_bindgen_version().unwrap(), "0.2.100");
        assert!(has_dioxus_version_mismatch(
            &Version::new(0, 7, 2),
            &locked.dioxus
        ));
    }

    #[test]
    fn workspace_without_deps_rejects_two_locked_wasm_bindgen_versions() {
        let lockfile = format!(
            "{LOCK_HEADER}{}{}",
            locked_wasm_bindgen("0.2.100"),
            locked_wasm_bindgen("0.2.101")
        );
        let (_, locked) = krates_without_deps(&lockfile).unwrap();
        assert!(locked.wasm_bindgen_version().is_err());
    }

    #[test]
    fn mixed_build_keeps_cargo_graph_and_optional_locked_web_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        for (path, manifest) in [
            (
                "app",
                "[dependencies]\ncore-lib = {path='../core'}\nwasm-bindgen = {path='../wasm-bindgen',optional=true}\n[features]\nweb = ['dep:wasm-bindgen']",
            ),
            ("core", ""),
            ("wasm-bindgen", ""),
        ] {
            let root = dir.path().join(path);
            let name = if path == "core" { "core-lib" } else { path };
            std::fs::create_dir_all(root.join("src")).unwrap();
            std::fs::write(root.join("src/lib.rs"), "").unwrap();
            std::fs::write(
                root.join("Cargo.toml"),
                format!(
                    "[package]\nname='{name}'\nversion='0.2.100'\nedition='2021'\n{manifest}\n"
                ),
            )
            .unwrap();
        }
        let mut metadata = krates::cm::MetadataCommand::new()
            .current_dir(dir.path().join("app"))
            .other_options(vec!["--offline".to_owned()])
            .exec()
            .unwrap();
        let locked = LockedVersions::from_metadata(&mut metadata).unwrap();
        let mut builder = krates::Builder::new();
        builder.workspace(true);
        let graph: Krates = builder.build_with_metadata(metadata, |_| {}).unwrap();
        assert!(graph.krates_by_name("core-lib").next().is_some());
        assert!(graph.krates_by_name("wasm-bindgen").next().is_none());
        let app = graph.krates_by_name("app").next().unwrap().krate;
        let paths = local_dependency_paths(&graph, app);
        assert!(paths.contains(&dunce::canonicalize(dir.path().join("wasm-bindgen")).unwrap()));
        assert_eq!(locked.wasm_bindgen_version().unwrap(), "0.2.100");
    }

    #[test]
    fn offline_watcher_follows_transitive_workspace_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = ['app', 'ui']\nexclude = ['common', 'leaf']\nresolver = '2'\n",
        )
        .unwrap();
        for (name, dep) in [
            ("app", "ui"),
            ("ui", "common"),
            ("common", "leaf"),
            ("leaf", ""),
        ] {
            let member = root.join(name);
            std::fs::create_dir_all(member.join("src")).unwrap();
            std::fs::write(member.join("src/lib.rs"), "").unwrap();
            let mut manifest =
                format!("[package]\nname = '{name}'\nversion = '0.1.0'\nedition = '2021'\n");
            if !dep.is_empty() {
                manifest.push_str(&format!(
                    "[dependencies]\n{dep} = {{ path = '../{dep}' }}\n"
                ));
            }
            std::fs::write(member.join("Cargo.toml"), manifest).unwrap();
        }
        let mut cmd = Cmd::new();
        cmd.manifest_path(root.join("Cargo.toml"));
        let mut metadata = krates::cm::MetadataCommand::from(cmd)
            .no_deps()
            .exec()
            .unwrap();
        LockedVersions::from_metadata(&mut metadata).unwrap();
        let mut builder = krates::Builder::new();
        builder.workspace(true);
        let krates: Krates = builder.build_with_metadata(metadata, |_| {}).unwrap();
        let app = krates.krates_by_name("app").next().unwrap().krate;
        let mut paths = local_dependency_paths(&krates, app);
        paths.sort();
        assert_eq!(
            paths,
            [root.join("common"), root.join("leaf"), root.join("ui")]
        );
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
