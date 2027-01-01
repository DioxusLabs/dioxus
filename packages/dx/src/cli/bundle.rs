use crate::{
    AppBuilder, BuildArgs, BuildId, BuildMode, BuildRequest, BundleFormat, CliSettings,
    PackageType, Platform, Workspace,
};
use anyhow::Context;
use path_absolutize::Absolutize;
use std::path::PathBuf;
use target_lexicon::{OperatingSystem, Triple};

use super::*;

/// Bundle an app and its assets.
///
/// This will produce a client `public` folder and the associated server executable in the output folder.
#[derive(Clone, Debug, Parser)]
pub struct Bundle {
    /// The package types to bundle
    #[clap(long)]
    pub package_types: Option<Vec<PackageType>>,

    /// The directory in which the final bundle will be placed.
    ///
    /// Relative paths will be placed relative to the current working directory if specified.
    /// Otherwise, the out_dir path specified in Dioxus.toml will be used (relative to the crate root).
    ///
    /// We will flatten the artifacts into this directory - there will be no differentiation between
    /// artifacts produced by different platforms.
    #[clap(long)]
    pub out_dir: Option<PathBuf>,

    /// The arguments for the dioxus build
    #[clap(flatten)]
    pub(crate) args: CommandWithPlatformOverrides<BuildArgs>,
}

impl Bundle {
    // todo: make sure to run pre-render static routes! we removed this from the other bundling step
    pub(crate) async fn bundle(mut self) -> Result<StructuredOutput> {
        tracing::info!("Bundling project...");

        self.args.inherit_prebuilt_platforms();
        self.force_ios_bundle_device_target_if_needed()?;
        let BuildTargets { client, server } = self.args.into_targets().await?;
        let inputs = std::iter::once(&client).chain(server.as_ref());
        for input in inputs.clone() {
            if input.artifact_source != crate::ArtifactSource::Cargo {
                input
                    .artifact_source
                    .check_output_tree(&client.bundle_dir(client.bundle))?;
            }
        }

        let client_artifacts = AppBuilder::started(&client, BuildMode::Base, BuildId::PRIMARY)?
            .finish_build()
            .await?;
        let mut server_artifacts = None;

        if let Some(server) = server.as_ref() {
            // If the server is present, we need to build it as well
            server_artifacts = Some(
                AppBuilder::started(server, BuildMode::Base, BuildId::SECONDARY)?
                    .finish_build()
                    .await?,
            );

            tracing::info!(path = ?client.root_dir(), "Server build completed successfully! 🚀");
        }

        // Fill platform-specific defaults for package types when omitted.
        if self.package_types.is_none() {
            self.package_types = Some(Self::default_package_types(client.bundle));
        }

        Self::validate_package_types_for_bundle(client.bundle, self.package_types.as_deref())?;

        let mut bundles = vec![];

        // Copy the server over if it exists
        if let Some(server) = server.as_ref() {
            bundles.push(server.main_exe());
        }

        // Create a list of bundles that we might need to copy.
        // Package-type based bundling is handled by the bundler module.
        match client.bundle {
            // Desktop and Android platforms use package-type dispatch in the bundler module.
            BundleFormat::MacOS
            | BundleFormat::Ios
            | BundleFormat::Linux
            | BundleFormat::Windows
            | BundleFormat::Android => {
                tracing::info!("Running package bundler...");
                for bundle in Self::bundle_with_package_types(&client, &self.package_types).await? {
                    bundles.extend(bundle.bundle_paths);
                }
            }

            // Web can use its root_dir directly.
            BundleFormat::Web => bundles.push(client.root_dir()),
            BundleFormat::Server => bundles.push(client.root_dir()),
        };

        // Copy the bundles to the output directory if one was specified
        let crate_outdir = client.crate_out_dir();
        if let Some(outdir) = self.out_dir.clone().or(crate_outdir) {
            let outdir = outdir
                .absolutize()
                .context("Failed to absolutize output directory")?;

            tracing::info!("Copying bundles to output directory: {}", outdir.display());

            std::fs::create_dir_all(&outdir)?;

            for bundle_path in bundles.iter_mut() {
                let destination = outdir.join(bundle_path.file_name().unwrap());
                for input in inputs.clone() {
                    input
                        .artifact_source
                        .check_bundle_copy(bundle_path, &destination)?;
                }

                tracing::debug!(
                    "Copying from {} to {}",
                    bundle_path.display(),
                    destination.display()
                );

                if bundle_path.is_dir() {
                    dircpy::CopyBuilder::new(&bundle_path, &destination)
                        .overwrite(true)
                        .run_par()
                        .context("Failed to copy the app to output directory")?;
                } else {
                    std::fs::copy(&bundle_path, &destination)
                        .context("Failed to copy the app to output directory")?;
                }

                *bundle_path = destination;
            }
        }

        println!("Bundled {} bundles:", bundles.len());
        for bundle_path in bundles.iter() {
            println!("{}", bundle_path.absolutize().unwrap().display());
        }

        let client = client_artifacts.into_structured_output();
        let server = server_artifacts.map(|s| s.into_structured_output());

        Ok(StructuredOutput::BundleOutput {
            bundles,
            client,
            server,
        })
    }

    async fn bundle_with_package_types(
        build: &BuildRequest,
        package_types: &Option<Vec<PackageType>>,
    ) -> Result<Vec<dx_bundler::Bundle>, Error> {
        use anyhow::bail;

        if matches!(
            build.bundle,
            BundleFormat::MacOS | BundleFormat::Linux | BundleFormat::Windows
        ) {
            let krate = &build;
            let exe = build.main_exe();

            _ = std::fs::remove_dir_all(krate.bundle_dir(build.bundle));

            let mut name: PathBuf = krate.executable_name().into();

            if build.triple.operating_system == OperatingSystem::Windows {
                name.set_extension("exe");
            }
            std::fs::create_dir_all(krate.bundle_dir(build.bundle))
                .context("Failed to create bundle directory")?;
            std::fs::copy(&exe, krate.bundle_dir(build.bundle).join(&name)).with_context(
                || "Failed to copy the output executable into the bundle directory",
            )?;

            // Check if required fields are provided instead of failing silently.
            if build.config.bundle.identifier.is_none() {
                bail!(
                    "\n\nBundle identifier was not provided in `Dioxus.toml`. Add it as:\n\n[bundle]\nidentifier = \"com.mycompany\"\n\n"
                );
            }
            if build.config.bundle.publisher.is_none() {
                bail!(
                    "\n\nBundle publisher was not provided in `Dioxus.toml`. Add it as:\n\n[bundle]\npublisher = \"MyCompany\"\n\n"
                );
            }
        }

        let package_types = package_types.clone().unwrap_or_default();
        let package = build.package();
        let android_gradle_bundle: Option<dx_bundler::AndroidGradleBundle<'_>> =
            if package_types.contains(&PackageType::Aab) {
                Some(Box::new(|| Box::pin(build.android_gradle_bundle())))
            } else {
                None
            };
        let request = dx_bundler::BundleRequest {
            product_name: build.bundled_app_name(),
            identifier: build.bundle_identifier(),
            version: package.version.to_string(),
            description: package.description.clone(),
            authors: package.authors.clone(),
            homepage: package.homepage.clone(),
            license: package.license.clone(),
            executable_name: build.executable_name().to_owned(),
            main_exe: build.main_exe(),
            bundle_dir: build.bundle_dir(build.bundle),
            asset_dir: build.bundle_asset_dir(),
            crate_dir: build.crate_dir(),
            target_triple: build.triple.to_string(),
            ios_app_dir: (build.bundle == BundleFormat::Ios).then(|| build.root_dir()),
            android_apk_path: (build.bundle == BundleFormat::Android)
                .then(|| build.android_apk_path()),
            android_gradle_bundle,
            config: build.config.bundle.clone(),
            tools_dir: Workspace::tools_dir(),
            prefer_no_downloads: CliSettings::prefer_no_downloads(),
            http_client: Some(crate::http_client::client().clone()),
        };
        let ctx = dx_bundler::BundleContext::new(request, package_types).await?;

        tracing::debug!("Bundling project for {:?}", ctx.package_types());

        let bundles = ctx.bundle_project().await.inspect_err(|err| {
            tracing::error!("Failed to bundle project: {:#?}", err);
            if cfg!(target_os = "macos") {
                tracing::error!("Make sure you have automation enabled in your terminal (https://github.com/tauri-apps/tauri/issues/3055#issuecomment-1624389208) and full disk access enabled for your terminal (https://github.com/tauri-apps/tauri/issues/3055#issuecomment-1624389208)");
            }
        })?;

        Ok(bundles)
    }

    fn default_package_types(bundle: BundleFormat) -> Vec<PackageType> {
        match bundle {
            BundleFormat::Web | BundleFormat::Server => Vec::new(),
            BundleFormat::MacOS => vec![PackageType::MacOsBundle, PackageType::Dmg],
            BundleFormat::Windows => vec![PackageType::Nsis],
            BundleFormat::Linux => vec![PackageType::AppImage],
            BundleFormat::Ios => vec![PackageType::Ipa],
            BundleFormat::Android => vec![PackageType::Aab],
        }
    }

    fn force_ios_bundle_device_target_if_needed(&mut self) -> Result<()> {
        let client_args = self
            .args
            .client
            .as_mut()
            .map(|args| &mut args.build_arguments)
            .unwrap_or(&mut self.args.shared.build_arguments);

        if client_args.platform == Platform::Ios && client_args.target.is_none() {
            client_args.target = Some("aarch64-apple-ios".parse::<Triple>()?);
        }

        Ok(())
    }

    fn validate_package_types_for_bundle(
        bundle: BundleFormat,
        package_types: Option<&[PackageType]>,
    ) -> Result<(), Error> {
        let Some(package_types) = package_types else {
            return Ok(());
        };

        let is_package_supported = |package_type: &PackageType| -> bool {
            match bundle {
                BundleFormat::MacOS => matches!(
                    package_type,
                    PackageType::MacOsBundle | PackageType::Dmg | PackageType::Updater
                ),
                BundleFormat::Linux => matches!(
                    package_type,
                    PackageType::Deb
                        | PackageType::Rpm
                        | PackageType::AppImage
                        | PackageType::Updater
                ),
                BundleFormat::Windows => {
                    matches!(
                        package_type,
                        PackageType::WindowsMsi | PackageType::Nsis | PackageType::Updater
                    )
                }
                BundleFormat::Android => {
                    matches!(package_type, PackageType::Apk | PackageType::Aab)
                }
                BundleFormat::Ios => matches!(package_type, PackageType::IosApp | PackageType::Ipa),
                BundleFormat::Web | BundleFormat::Server => false,
            }
        };

        if let Some(invalid) = package_types.iter().find(|pt| !is_package_supported(pt)) {
            anyhow::bail!(
                "Package type '{invalid:?}' is not supported for bundle format '{bundle}'."
            );
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Bundle;
    use crate::{
        BuildArgs, BundleFormat, PackageType, Platform, cli::CommandWithPlatformOverrides,
    };

    #[test]
    fn bundle_formats_have_default_package_types() {
        assert_eq!(
            Bundle::default_package_types(BundleFormat::Ios),
            vec![PackageType::Ipa]
        );
        assert_eq!(
            Bundle::default_package_types(BundleFormat::Android),
            vec![PackageType::Aab]
        );
        assert_eq!(
            Bundle::default_package_types(BundleFormat::MacOS),
            vec![PackageType::MacOsBundle, PackageType::Dmg]
        );
        assert_eq!(
            Bundle::default_package_types(BundleFormat::Windows),
            vec![PackageType::Nsis]
        );
        assert_eq!(
            Bundle::default_package_types(BundleFormat::Linux),
            vec![PackageType::AppImage]
        );
        assert_eq!(Bundle::default_package_types(BundleFormat::Web), vec![]);
        assert_eq!(Bundle::default_package_types(BundleFormat::Server), vec![]);
    }

    #[test]
    fn default_package_types_are_valid_for_their_bundle_format() {
        for bundle_format in [
            BundleFormat::Web,
            BundleFormat::MacOS,
            BundleFormat::Windows,
            BundleFormat::Linux,
            BundleFormat::Server,
            BundleFormat::Ios,
            BundleFormat::Android,
        ] {
            let package_types = Bundle::default_package_types(bundle_format);
            Bundle::validate_package_types_for_bundle(bundle_format, Some(&package_types)).unwrap();
        }
    }

    #[test]
    fn omitted_package_types_are_filled_with_defaults() {
        let mut package_types = None;
        if package_types.is_none() {
            package_types = Some(Bundle::default_package_types(BundleFormat::Linux));
        }

        assert_eq!(package_types, Some(vec![PackageType::AppImage]));
    }

    #[test]
    fn validates_ios_package_types() {
        assert!(
            Bundle::validate_package_types_for_bundle(
                BundleFormat::Ios,
                Some(&[PackageType::IosApp, PackageType::Ipa]),
            )
            .is_ok()
        );

        assert!(Bundle::validate_package_types_for_bundle(
            BundleFormat::Ios,
            Some(&[PackageType::Dmg]),
        )
        .is_err());
    }

    #[test]
    fn bundle_ios_defaults_to_device_target() {
        let mut bundle = Bundle {
            package_types: None,
            out_dir: None,
            args: CommandWithPlatformOverrides {
                shared: BuildArgs {
                    build_arguments: crate::TargetArgs {
                        platform: Platform::Ios,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..Default::default()
            },
        };

        bundle.force_ios_bundle_device_target_if_needed().unwrap();

        assert_eq!(
            bundle.args.shared.build_arguments.target,
            Some("aarch64-apple-ios".parse().unwrap())
        );
    }
}
