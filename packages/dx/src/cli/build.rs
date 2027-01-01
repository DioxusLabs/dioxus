use dx_wire_format::StructuredBuildArtifacts;

use crate::{
    Anonymized, AppBuilder, ArtifactSource, BuildArtifacts, BuildId, BuildMode, BuildRequest,
    BundleFormat, Platform, TargetArgs, Workspace, cli::*,
};

/// Build the Rust Dioxus app and all of its assets.
///
/// Produces a final output build. If a "server" feature is present in the package's Cargo.toml, it will
/// be considered a fullstack app and the server will be built as well.
#[derive(Clone, Debug, Default, Parser)]
pub struct BuildArgs {
    /// Enable fullstack mode [default: false]
    ///
    /// This is automatically detected from `dx serve` if the "fullstack" feature is enabled by default.
    #[arg(
        long,
        default_missing_value = "true",
        num_args = 0..=1,
    )]
    pub(crate) fullstack: Option<bool>,

    /// Pre-render all routes returned from the app's `/static_routes` endpoint [default: false]
    #[clap(long)]
    pub(crate) ssg: bool,

    /// Force a "fat" binary, required to use `dx build-tools hotpatch`
    #[clap(long)]
    pub(crate) fat_binary: bool,

    /// This flag only applies to fullstack builds. By default fullstack builds will run the server
    /// and client builds in parallel. This flag will force the client build to finish before the server build starts. [default: false]
    ///
    /// If CI is enabled, this will be set to true by default.
    ///
    #[clap(
        long, default_missing_value = "true",
        num_args = 0..=1,
    )]
    pub(crate) force_sequential: Option<bool>,

    /// Arguments for the build itself
    #[clap(flatten)]
    pub(crate) build_arguments: TargetArgs,
}

impl BuildArgs {
    pub(crate) fn force_sequential_build(&self) -> bool {
        self.force_sequential
            .unwrap_or_else(|| std::env::var("CI").is_ok())
    }
}

fn should_build_sequentially(force_sequential: bool, ssg: bool) -> bool {
    // SSG renders into the client output, so the client must refresh index.html before the server
    // reads it as the render template. Otherwise repeated builds can render into stale SSG output.
    force_sequential || ssg
}

impl Anonymized for BuildArgs {
    fn anonymized(&self) -> Value {
        json! {{
            "fullstack": self.fullstack,
            "ssg": self.ssg,
            "build_arguments": self.build_arguments.anonymized(),
        }}
    }
}

pub struct BuildTargets {
    pub client: BuildRequest,
    pub server: Option<BuildRequest>,
}

impl CommandWithPlatformOverrides<BuildArgs> {
    pub(crate) fn has_prebuilt(&self) -> bool {
        self.with_client_or_shared(|args| args.build_arguments.prebuilt_exe.is_some())
            || self.with_server_or_shared(|args| args.build_arguments.prebuilt_exe.is_some())
    }

    pub(crate) fn inherit_prebuilt_platforms(&mut self) {
        // Platform::update_from_arg_matches resets an omitted alias to Unknown. In
        // `--web @client --prebuilt-exe ...` the client still needs the shared platform.
        if !self.has_prebuilt() {
            return;
        }
        if let Some(client) = &mut self.client
            && client.build_arguments.platform == Platform::Unknown
        {
            client.build_arguments.platform = self.shared.build_arguments.platform;
        }
        if let Some(server) = &mut self.server
            && server.build_arguments.platform == Platform::Unknown
            && server.build_arguments.bundle.is_none()
        {
            server.build_arguments.platform = Platform::Server;
        }
    }

    /// We need to decompose the combined `BuildArgs` into the individual targets that we need to build.
    ///
    /// Only in a few cases do we spin out an additional server binary:
    /// - the fullstack feature is passed
    /// - the fullstack flag is enabled
    /// - the server flag is enabled
    ///
    /// The buildtargets configuration comes in two flavors:
    /// - implied via the `fullstack` feature
    /// - explicit when using `@server and @client`
    ///
    /// We use the client arguments to build the client target, and then make a few changes to make
    /// the server target.
    ///
    /// The `--fullstack` feature is basically the same as passing `--features fullstack`
    ///
    /// Some examples:
    /// ```shell, ignore
    /// dx serve --target wasm32-unknown-unknown --fullstack            # serves both client and server
    /// dx serve --target wasm32-unknown-unknown --features fullstack   # serves both client and server
    /// dx serve --target wasm32-unknown-unknown                        # only serves the client
    /// dx serve --target wasm32-unknown-unknown                        # servers both if `fullstack` is enabled on dioxus
    /// dx serve @client --target wasm32-unknown-unknown                # only serves the client
    /// dx serve @client --target wasm32-unknown-unknown --fullstack    # serves both client and server
    /// ```
    ///
    /// Currently it is not possible to serve the server without the client, but this could be added in the future.
    pub async fn into_targets(mut self) -> Result<BuildTargets> {
        self.inherit_prebuilt_platforms();
        if self.has_prebuilt()
            && (self.shared.fat_binary
                || self.client.as_ref().is_some_and(|args| args.fat_binary)
                || self.server.as_ref().is_some_and(|args| args.fat_binary))
        {
            anyhow::bail!(
                "--prebuilt-exe cannot be used with --fat-binary; hot-patching requires dx to compile the app"
            );
        }
        // The client args are the `@client` arguments, or the shared build arguments if @client is not specified.
        let client_args = &self.client.as_ref().unwrap_or(&self.shared).build_arguments;

        // A mixed build still needs Cargo's resolved dependency graph for the compiled target.
        let may_infer_cargo_server = self.server.is_none()
            && client_args.platform != Platform::Server
            && self.shared.build_arguments.prebuilt_exe.is_none();
        let explicit_cargo_server = self
            .server
            .as_ref()
            .is_some_and(|s| s.build_arguments.prebuilt_exe.is_none())
            || (may_infer_cargo_server && self.shared.fullstack == Some(true));
        let without_deps = client_args.prebuilt_exe.is_some() && !explicit_cargo_server;
        let mut workspace = if without_deps {
            Workspace::current_without_deps().await?
        } else if self.has_prebuilt() {
            Workspace::current_mixed().await?
        } else {
            Workspace::current().await?
        };
        // Only feature-based fullstack inference can reveal a Cargo server after loading
        // the client. Report version diagnostics once, even when client selection fails.
        let mut client = BuildRequest::new(client_args, workspace.clone())
            .await
            .inspect_err(|_| workspace.check_dioxus_version_against_cli())?;
        if without_deps && may_infer_cargo_server && client.fullstack_feature_enabled() {
            workspace = Workspace::current_mixed().await?;
            let mut resolved_args = client_args.clone();
            resolved_args.session_cache_dir = Some(client.session_cache_dir.clone());
            client = BuildRequest::new(&resolved_args, workspace.clone())
                .await
                .inspect_err(|_| workspace.check_dioxus_version_against_cli())?;
        }
        workspace.check_dioxus_version_against_cli();

        // Create the server build request if needed
        let mut server = None;
        if matches!(self.shared.fullstack, Some(true))
            || client.fullstack_feature_enabled()
            || self.server.is_some()
        {
            match self.server.as_mut() {
                Some(server_args) => {
                    // Make sure we set the client target here so @server knows to place its output into the @client target directory.
                    server_args.build_arguments.client_target = Some(client.main_target.clone());

                    // We don't override anything except the bundle format since @server usually implies a server output
                    server_args.build_arguments.bundle = server_args
                        .build_arguments
                        .bundle
                        .or(Some(BundleFormat::Server));

                    server = Some(
                        BuildRequest::new(&server_args.build_arguments, workspace.clone()).await?,
                    );
                }
                None if client_args.platform == Platform::Server => {
                    // If the user requests a server build with `--server`, then we don't need to build a separate server binary.
                    // There's no client to use, so even though fullstack is true, we only build the server.
                }
                None => {
                    let mut args = self.shared.build_arguments.clone();
                    args.platform = crate::Platform::Server;
                    args.renderer = Some(crate::Renderer::Server);
                    args.bundle = Some(crate::BundleFormat::Server);
                    args.target = Some(target_lexicon::Triple::host());
                    server = Some(BuildRequest::new(&args, workspace.clone()).await?);
                }
            }
        }

        if let Some(server) = &server
            && self.has_prebuilt()
            && client.main_exe() == server.main_exe()
        {
            anyhow::bail!(
                "Client and server would write the same executable. Specify distinct platforms with @client and @server --server"
            );
        }
        if let ArtifactSource::Prebuilt { exe } = &client.artifact_source
            && let Some(ArtifactSource::Prebuilt { exe: other }) =
                server.as_ref().map(|s| &s.artifact_source)
            && same_file::is_same_file(exe, other)?
        {
            anyhow::bail!(
                "The client and server need their own executables. Pass them with `@client --prebuilt-exe <client> @server --prebuilt-exe <server>`"
            );
        }

        // Check both inputs before either target can clear or populate its output directory.
        let targets = std::iter::once(&client).chain(server.as_ref());
        if self.has_prebuilt() {
            let dir = client.package_manifest_dir();
            let app = &client.config.application;
            if crate::TailwindCli::autodetect(&dir, &app.tailwind_input).is_some() {
                let output =
                    dir.join(app.tailwind_output.as_deref().unwrap_or_else(|| {
                        std::path::Path::new(crate::TailwindCli::DEFAULT_OUTPUT)
                    }));
                for input in targets.clone() {
                    input.artifact_source.check_output(&output)?;
                }
            }
        }
        for input in targets.clone() {
            for target in targets.clone() {
                input.artifact_source.check_build_outputs(target)?;
            }
        }

        Ok(BuildTargets { client, server })
    }

    pub async fn build(self) -> Result<StructuredOutput> {
        tracing::info!("Building project...");

        let ssg = self.shared.ssg;
        let force_sequential = should_build_sequentially(self.shared.force_sequential_build(), ssg);
        let mode = match self.shared.fat_binary {
            true => BuildMode::Fat,
            false => BuildMode::Base,
        };
        let targets = self.into_targets().await?;

        let build_client = Self::build_client_inner(&targets.client, mode.clone());
        let build_server = Self::build_server_inner(&targets.server, mode.clone(), ssg);

        let (client, server) = match force_sequential {
            true => (build_client.await, build_server.await),
            false => tokio::join!(build_client, build_server),
        };

        Ok(StructuredOutput::BuildsFinished {
            client: client?.into_structured_output(),
            server: server?.map(|s| s.into_structured_output()),
        })
    }

    pub(crate) async fn build_client_inner(
        request: &BuildRequest,
        mode: BuildMode,
    ) -> Result<BuildArtifacts> {
        AppBuilder::started(request, mode, BuildId::PRIMARY)?
            .finish_build()
            .await
            .inspect(|_| {
                tracing::info!(path = ?request.root_dir(), "Client build completed successfully! 🚀");
            })
    }

    pub(crate) async fn build_server_inner(
        request: &Option<BuildRequest>,
        mode: BuildMode,
        ssg: bool,
    ) -> Result<Option<BuildArtifacts>> {
        let Some(server) = request.as_ref() else {
            return Ok(None);
        };

        // If the server is present, we need to build it as well
        let mut server_build = AppBuilder::started(server, mode, BuildId::SECONDARY)?;
        let server_artifacts = server_build.finish_build().await?;

        // Run SSG and cache static routes
        if ssg {
            server_build.pre_render_static_routes(None, None).await?;
        }

        tracing::info!(path = ?server.root_dir(), "Server build completed successfully! 🚀");

        Ok(Some(server_artifacts))
    }
}

impl BuildArtifacts {
    pub(crate) fn into_structured_output(self) -> StructuredBuildArtifacts {
        // Extract the tip crate's args for the structured output.
        // The tip crate is identified by replacing hyphens with underscores in the target name,
        // but since we don't have the BuildRequest here, we look for the entry with link_args
        // (only the tip crate has link_args attached) or fall back to any entry.
        let (rustc_args, rustc_envs, rustc_cwd) = self
            .workspace_rustc
            .rustc_args
            .iter()
            .find(|(k, _v)| k.ends_with(".bin"))
            .map(|f| (f.1.args.clone(), f.1.envs.clone(), f.1.cwd.clone()))
            .unwrap_or_default();

        StructuredBuildArtifacts {
            path: self.root_dir,
            exe: self.exe,
            rustc_args,
            rustc_envs,
            cwd: rustc_cwd,
            link_args: self.workspace_rustc.link_args,
            assets: self.assets.unique_assets().cloned().collect(),
        }
    }
}
