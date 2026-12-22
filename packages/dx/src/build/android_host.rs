//! Detects which crate hosts the app's Android activity, so that `dx` can generate a matching
//! `MainActivity`.
//!
//! The renderer isn't enough to decide this: a native app might use `NativeActivity` or
//! `GameActivity`. Instead we look at the crates that are active in the dependency tree for the
//! exact package, features and target being built. The workspace's `krates` graph can't be used
//! here since it covers every target and only the default features.

use crate::{BuildRequest, Renderer, Result};
use anyhow::{Context, bail};
use krates::cm::{MetadataCommand, TargetKind};
use krates::semver::Version;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The kind of activity that `dx` generates for an Android app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AndroidHost {
    /// `WryActivity`, whose lifecycle callbacks are implemented by `tao`.
    Wry,
    /// `android.app.NativeActivity`, driven by `android-activity`.
    NativeActivity,
    /// `com.google.androidgamesdk.GameActivity`, driven by `android-activity`.
    GameActivity {
        /// The `androidx.games:games-activity` version matching the crate's C++ sources.
        version: String,
    },
}

const TAO: &str = "tao";
const ANDROID_ACTIVITY: &str = "android-activity";
const WINIT_ANDROID_VIEW: &str = "winit-android-view";
const HOST_CRATES: [&str; 3] = [TAO, ANDROID_ACTIVITY, WINIT_ANDROID_VIEW];

/// The host crates that are active in a build. If several versions of a crate are active,
/// only the newest is kept.
#[derive(Debug, Default)]
struct ActiveHosts(Vec<HostCrate>);

#[derive(Debug)]
struct HostCrate {
    name: String,
    version: Version,
    features: BTreeSet<String>,
}

impl ActiveHosts {
    /// Parse the output of `cargo tree --prefix none --format "{p}|{f}"`.
    fn parse(tree: &str) -> Self {
        let mut hosts = Self::default();

        for line in tree.lines() {
            // `{p}` is `name v1.2.3`, optionally followed by a source. Repeated packages end in ` (*)`.
            let Some((package, features)) = line.trim_end_matches(" (*)").rsplit_once('|') else {
                continue;
            };
            let mut package = package.split_whitespace();
            let (Some(name), Some(version)) = (package.next(), package.next()) else {
                continue;
            };

            if !HOST_CRATES.contains(&name) {
                continue;
            }
            let Ok(version) = Version::parse(version.trim_start_matches('v')) else {
                continue;
            };
            let host = HostCrate {
                name: name.to_string(),
                version,
                features: features
                    .split(',')
                    .filter(|f| !f.is_empty())
                    .map(String::from)
                    .collect(),
            };

            match hosts.0.iter_mut().find(|h| h.name == host.name) {
                Some(existing) if existing.version >= host.version => {}
                Some(existing) => *existing = host,
                None => hosts.0.push(host),
            }
        }

        hosts
    }

    /// Choose the crate that owns the activity, using an explicitly requested renderer to settle ties.
    fn select(&self, renderer: Option<Renderer>) -> Result<Option<&HostCrate>> {
        if self.0.len() <= 1 {
            return Ok(self.0.first());
        }

        let matching: Vec<_> = self
            .0
            .iter()
            .filter(|host| match renderer {
                Some(Renderer::Webview) => host.name == TAO,
                Some(Renderer::Native) => host.name != TAO,
                _ => true,
            })
            .collect();

        match matching.as_slice() {
            [host] => Ok(Some(*host)),
            _ => bail!(
                "Multiple crates that can host an Android activity are active: {}. Disable the ones you \
                don't need, pick one with `--renderer`, or set `android_main_activity` in the \
                [application] section of your Dioxus.toml.",
                self.0
                    .iter()
                    .map(|host| host.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

impl BuildRequest {
    /// Work out which activity to generate from the crates that are active in this build.
    pub(crate) fn detect_android_host(&self) -> Result<AndroidHost> {
        let hosts = ActiveHosts::parse(&self.android_dependency_tree()?);
        tracing::debug!("Active Android host crates: {hosts:?}");

        let Some(HostCrate {
            name,
            version,
            features,
        }) = hosts.select(self.renderer)?
        else {
            return Ok(AndroidHost::Wry);
        };

        let host = match name.as_str() {
            TAO => AndroidHost::Wry,
            ANDROID_ACTIVITY => {
                match (
                    features.contains("native-activity"),
                    features.contains("game-activity"),
                ) {
                    (true, false) => AndroidHost::NativeActivity,
                    (false, true) => AndroidHost::GameActivity {
                        version: self.game_activity_version(version)?,
                    },
                    (false, false) => bail!(
                        "`android-activity` needs either its `native-activity` or `game-activity` feature. \
                        Enable one by adding this to your Cargo.toml:\n\n\
                        [target.'cfg(target_os = \"android\")'.dependencies]\n\
                        android-activity = {{ version = \"{version}\", features = [\"native-activity\"] }}"
                    ),
                    (true, true) => bail!(
                        "The `native-activity` and `game-activity` features of `android-activity` are both \
                        enabled, but they can't be used together. Disable one of them."
                    ),
                }
            }
            _ => bail!(
                "dx can't generate an activity for `{name}` yet. Set `android_main_activity` in the \
                [application] section of your Dioxus.toml to provide one."
            ),
        };

        tracing::debug!("Using Android host: {host:?}");
        Ok(host)
    }

    /// Run `cargo tree` with the same package, features and target as the build itself.
    fn android_dependency_tree(&self) -> Result<String> {
        // Examples can also use dev-dependencies
        let edges = match self.executable_type() {
            TargetKind::Example => "normal,dev",
            _ => "normal",
        };

        let output = Command::new("cargo")
            .current_dir(self.package_manifest_dir())
            .args(["tree", "--prefix", "none", "--format", "{p}|{f}"])
            .args(["--edges", edges])
            .args(["--target", &self.triple.to_string()])
            // The full ID, since a dependency might share the name of the app
            .args(["--package", &self.package().id.repr])
            .args(self.cargo_feature_arguments())
            .args(crate::verbosity_or_default().cargo_lock_arguments())
            .output()
            .context("Failed to run `cargo tree`")?;

        if !output.status.success() {
            bail!(
                "Failed to read the Android dependency tree: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(String::from_utf8(output.stdout)?)
    }

    /// Find the version of the `games-activity` library that the given version of
    /// `android-activity` was written against.
    fn game_activity_version(&self, crate_version: &Version) -> Result<String> {
        let mut options = self.cargo_feature_arguments();
        options.extend(["--filter-platform".to_string(), self.triple.to_string()]);
        options.extend(crate::verbosity_or_default().cargo_lock_arguments());

        let metadata = MetadataCommand::new()
            .current_dir(self.package_manifest_dir())
            .other_options(options)
            .exec()
            .context("Failed to locate the source of `android-activity`")?;

        let package = metadata
            .packages
            .iter()
            .find(|p| p.name.as_str() == ANDROID_ACTIVITY && p.version == *crate_version)
            .context("Failed to locate the source of `android-activity`")?;

        let mut source = PathBuf::from(&package.manifest_path);
        source.pop();

        // The crate's build script lets this variable replace its bundled C++ sources. A relative
        // path is relative to the crate.
        if let Some(games_sdk) = std::env::var_os("ANDROID_GAMES_SDK") {
            source.push(games_sdk);
        }

        find_game_activity_version(&source)
    }
}

/// Search the C++ headers in a directory for the `GAMEACTIVITY_*_VERSION` macros.
fn find_game_activity_version(source: &Path) -> Result<String> {
    let versions: BTreeSet<String> = walkdir::WalkDir::new(source)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "h"))
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        .filter_map(|header| parse_game_activity_version(&String::from_utf8_lossy(&header)))
        .collect();

    match versions.iter().next() {
        Some(version) if versions.len() == 1 => Ok(version.clone()),
        Some(_) => bail!(
            "Found multiple GameActivity versions in {}: {}",
            source.display(),
            versions.into_iter().collect::<Vec<_>>().join(", ")
        ),
        None => bail!(
            "Failed to read the GameActivity version from the `android-activity` headers in {}",
            source.display()
        ),
    }
}

fn parse_game_activity_version(header: &str) -> Option<String> {
    let component = |name: &str| {
        header.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("#define") && words.next() == Some(name))
                .then(|| words.next()?.parse::<u32>().ok())
                .flatten()
        })
    };

    Some(format!(
        "{}.{}.{}",
        component("GAMEACTIVITY_MAJOR_VERSION")?,
        component("GAMEACTIVITY_MINOR_VERSION")?,
        component("GAMEACTIVITY_BUGFIX_VERSION")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_active_hosts() {
        let hosts = ActiveHosts::parse(
            "app v0.1.0 (/tmp/app)|default\n\
            android-activity v0.6.1|default,native-activity\n\
            winit-android v0.31.0-beta.5|\n\
            android-activity v0.6.1|default,native-activity (*)\n",
        );

        assert_eq!(hosts.0.len(), 1);
        let host = &hosts.0[0];
        assert_eq!(host.name, ANDROID_ACTIVITY);
        assert_eq!(host.version, Version::new(0, 6, 1));
        assert!(host.features.contains("native-activity"));
        assert!(!host.features.contains("game-activity"));
    }

    #[test]
    fn keeps_newest_version() {
        for tree in [
            "android-activity v0.9.0|native-activity\nandroid-activity v0.10.0|game-activity\n",
            "android-activity v0.10.0|game-activity\nandroid-activity v0.9.0|native-activity\n",
        ] {
            let hosts = ActiveHosts::parse(tree);
            assert_eq!(hosts.0.len(), 1);
            let host = &hosts.0[0];
            assert_eq!(host.version, Version::new(0, 10, 0));
            assert_eq!(host.features, BTreeSet::from(["game-activity".to_string()]));
        }
    }

    #[test]
    fn renderer_settles_ties() {
        let none = ActiveHosts::parse("wry v0.57.0|\n");
        assert!(none.select(None).unwrap().is_none());

        let both = ActiveHosts::parse("tao v0.37.1|\nandroid-activity v0.6.1|native-activity\n");
        assert!(both.select(None).is_err());

        let host = both.select(Some(Renderer::Webview)).unwrap().unwrap();
        assert_eq!(host.name, TAO);
        let host = both.select(Some(Renderer::Native)).unwrap().unwrap();
        assert_eq!(host.name, ANDROID_ACTIVITY);
    }

    #[test]
    fn parses_game_activity_version() {
        let header = "#define GAMEACTIVITY_MAJOR_VERSION 4\n\
            #define GAMEACTIVITY_MINOR_VERSION 4\n\
            #define GAMEACTIVITY_BUGFIX_VERSION 0\n\
            #define GAMEACTIVITY_PACKED_VERSION \\\n";
        assert_eq!(parse_game_activity_version(header).unwrap(), "4.4.0");
        assert_eq!(parse_game_activity_version("#pragma once\n"), None);
    }
}
