use crate::config::component::ComponentConfig;

use super::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct DioxusConfig {
    #[serde(default)]
    pub(crate) application: ApplicationConfig,

    #[serde(default)]
    pub(crate) web: WebConfig,

    #[serde(default)]
    pub(crate) bundle: BundleConfig,

    #[serde(default)]
    pub(crate) components: ComponentConfig,

    /// Unified permissions configuration.
    /// Permissions declared here are automatically mapped to platform-specific
    /// identifiers (AndroidManifest.xml, Info.plist, etc.)
    #[serde(default)]
    pub(crate) permissions: PermissionsConfig,

    /// Unified deep linking configuration.
    /// URL schemes and universal links declared here are mapped to platform-specific
    /// configurations. Use `[ios]`, `[android]`, `[macos]` sections for overrides.
    #[serde(default)]
    pub(crate) deep_links: DeepLinkConfig,

    /// Unified background mode configuration.
    /// Background capabilities declared here are mapped to platform-specific
    /// configurations. Use `[ios]`, `[android]` sections for overrides.
    #[serde(default)]
    pub(crate) background: BackgroundConfig,

    /// iOS-specific configuration.
    #[serde(default)]
    pub(crate) ios: IosConfig,

    /// Android-specific configuration.
    #[serde(default)]
    pub(crate) android: AndroidConfig,

    /// macOS-specific configuration.
    #[serde(default)]
    pub(crate) macos: MacosConfig,

    /// Windows-specific configuration.
    #[serde(default)]
    pub(crate) windows: WindowsConfig,

    /// Linux-specific configuration.
    #[serde(default)]
    pub(crate) linux: LinuxConfig,
}

/// Platform identifier for bundle resolution.
/// This is separate from the CLI's Platform enum which includes Server and Unknown variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundlePlatform {
    Ios,
    Android,
    MacOS,
    Windows,
    Linux,
    Web,
}

impl From<crate::BundleFormat> for BundlePlatform {
    fn from(format: crate::BundleFormat) -> Self {
        match format {
            crate::BundleFormat::Ios => BundlePlatform::Ios,
            crate::BundleFormat::Android => BundlePlatform::Android,
            crate::BundleFormat::MacOS => BundlePlatform::MacOS,
            crate::BundleFormat::Windows => BundlePlatform::Windows,
            crate::BundleFormat::Linux => BundlePlatform::Linux,
            crate::BundleFormat::Web | crate::BundleFormat::Server => BundlePlatform::Web,
        }
    }
}

impl DioxusConfig {
    /// These bundle inputs are otherwise resolved against the process working directory.
    pub(crate) fn resolve_bundle_paths(&mut self, dir: &krates::Utf8Path) {
        let bundle = &mut self.bundle;
        let resolve = |path: &mut String| {
            if !path.is_empty() {
                *path = dir.join(path.as_str()).into_string();
            }
        };
        for paths in [&mut bundle.resources, &mut bundle.external_bin]
            .into_iter()
            .flatten()
        {
            paths.iter_mut().for_each(resolve);
        }
        if let Some(macos) = &mut bundle.macos {
            macos.frameworks.iter_mut().flatten().for_each(resolve);
            if let Some(path) = &mut macos.entitlements {
                resolve(path);
            }
        }
        if let Some(path) = bundle
            .deb
            .as_mut()
            .and_then(|deb| deb.desktop_template.as_mut())
        {
            *path = dir.as_std_path().join(&*path);
        }
        if let Some(path) = bundle
            .windows
            .as_mut()
            .and_then(|windows| windows.icon_path.as_mut())
        {
            *path = dir.as_std_path().join(&*path);
        }
    }

    /// Get the resolved bundle identifier for a specific platform.
    /// Platform-specific identifiers override the base bundle identifier.
    pub fn resolved_identifier(&self, platform: BundlePlatform) -> Option<&str> {
        let platform_override = match platform {
            BundlePlatform::Ios => self.ios.identifier.as_deref(),
            BundlePlatform::Android => self.android.identifier.as_deref(),
            BundlePlatform::MacOS => self.macos.identifier.as_deref(),
            BundlePlatform::Windows => self.windows.identifier.as_deref(),
            BundlePlatform::Linux => self.linux.identifier.as_deref(),
            BundlePlatform::Web => None,
        };
        platform_override.or(self.bundle.identifier.as_deref())
    }
}

impl Default for DioxusConfig {
    fn default() -> Self {
        Self {
            application: ApplicationConfig {
                name: None,
                asset_dir: None,
                out_dir: None,
                public_dir: Some("public".into()),
                tailwind_input: None,
                tailwind_output: None,
                ios_info_plist: None,
                android_manifest: None,
                android_main_activity: None,
                android_min_sdk_version: None,
                macos_info_plist: None,
                ios_entitlements: None,
                macos_entitlements: None,
            },
            web: WebConfig {
                app: WebAppConfig {
                    title: default_title(),
                    base_path: None,
                },
                proxy: vec![],
                watcher: Default::default(),
                resource: WebResourceConfig {
                    dev: WebDevResourceConfig {
                        style: vec![],
                        script: vec![],
                    },
                    style: Some(vec![]),
                    script: Some(vec![]),
                },
                https: WebHttpsConfig {
                    enabled: None,
                    mkcert: None,
                    key_path: None,
                    cert_path: None,
                },
                pre_compress: false,
                wasm_opt: Default::default(),
            },
            bundle: BundleConfig::default(),
            components: ComponentConfig::default(),
            permissions: PermissionsConfig::default(),
            deep_links: DeepLinkConfig::default(),
            background: BackgroundConfig::default(),
            ios: IosConfig::default(),
            android: AndroidConfig::default(),
            macos: MacosConfig::default(),
            windows: WindowsConfig::default(),
            linux: LinuxConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_bundle_inputs_resolve_from_the_selected_package() {
        let mut config: DioxusConfig = toml::from_str(
            r#"
            [bundle]
            resources = ["data.txt"]
            external_bin = ["bin/helper"]
            [bundle.deb]
            desktop_template = "app.desktop"
            [bundle.macos]
            entitlements = "permissions.plist"
            frameworks = ["App.framework"]
            [bundle.windows]
            icon_path = "app.ico"
        "#,
        )
        .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let dir = krates::Utf8Path::from_path(temp.path()).unwrap();
        config.resolve_bundle_paths(dir);
        let bundle = config.bundle;
        assert_eq!(bundle.resources.unwrap()[0], dir.join("data.txt").as_str());
        assert_eq!(
            bundle.external_bin.unwrap()[0],
            dir.join("bin/helper").as_str()
        );
        let macos = bundle.macos.unwrap();
        assert_eq!(
            macos.entitlements.unwrap(),
            dir.join("permissions.plist").as_str()
        );
        assert_eq!(
            macos.frameworks.unwrap()[0],
            dir.join("App.framework").as_str()
        );
        assert_eq!(
            bundle.deb.unwrap().desktop_template.unwrap(),
            temp.path().join("app.desktop")
        );
        assert_eq!(
            bundle.windows.unwrap().icon_path.unwrap(),
            temp.path().join("app.ico")
        );
    }

    #[test]
    fn static_dir_defaults_to_public() {
        let config = DioxusConfig::default();
        assert_eq!(
            config.application.public_dir,
            Some(std::path::PathBuf::from("public"))
        );
    }

    #[test]
    fn static_dir_can_be_overridden() {
        let source = r#"
            [application]
            public_dir = "public2"
        "#;

        let config: DioxusConfig = toml::from_str(source).expect("parse config");
        assert_eq!(
            config.application.public_dir.as_deref(),
            Some(std::path::Path::new("public2"))
        );
    }

    #[test]
    fn static_dir_can_be_disabled() {
        let source = r#"
            [application]
            public_dir = ""
        "#;

        let config: DioxusConfig = toml::from_str(source).expect("parse config");
        assert_eq!(config.application.public_dir.as_deref(), None);
    }
}
