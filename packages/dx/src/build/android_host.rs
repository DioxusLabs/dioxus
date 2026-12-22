//! Detects which crate hosts the app's Android activity, so that `dx` can generate a matching
//! `MainActivity`.
//!
//! The renderer isn't enough to decide this: a native app might use `NativeActivity` or
//! `GameActivity`. Instead we look at the crates that cargo reports compiling for the app.

use crate::{Renderer, Result};
use anyhow::bail;
use cargo_metadata::Artifact;
use krates::{Kid, cm::PackageId, semver::Version};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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

/// The host crates that were compiled in a build, by name. If there are several versions of a crate,
/// only the newest is kept.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActiveAndroidHosts(BTreeMap<String, HostCrate>);

#[derive(Debug, Clone)]
struct HostCrate {
    name: String,
    version: Version,
    features: Vec<String>,
    manifest_path: PathBuf,
}

impl ActiveAndroidHosts {
    /// Record a compiled crate if it can host an activity.
    pub(crate) fn record(&mut self, artifact: &Artifact) {
        let id = Kid::from(PackageId {
            repr: artifact.package_id.repr.clone(),
        });
        if !HOST_CRATES.contains(&id.name()) {
            return;
        }
        let Ok(version) = Version::parse(id.version()) else {
            return;
        };

        match self.0.get(id.name()) {
            Some(existing) if existing.version >= version => {}
            _ => {
                let host = HostCrate {
                    name: id.name().to_string(),
                    version,
                    features: artifact.features.clone(),
                    manifest_path: artifact.manifest_path.clone().into(),
                };
                self.0.insert(host.name.clone(), host);
            }
        }
    }

    /// Work out which activity to generate.
    pub(crate) fn detect(&self, renderer: Option<Renderer>) -> Result<AndroidHost> {
        let Some(host) = self.select(renderer)? else {
            return Ok(AndroidHost::Wry);
        };

        match host.name.as_str() {
            TAO => Ok(AndroidHost::Wry),
            ANDROID_ACTIVITY => Ok(match host.game_activity_version()? {
                Some(version) => AndroidHost::GameActivity { version },
                None => AndroidHost::NativeActivity,
            }),
            name => bail!(
                "dx can't generate an activity for `{name}` yet. Set `android_main_activity` in the \
                [application] section of your Dioxus.toml to provide one."
            ),
        }
    }

    /// The `games-activity` version that the app needs, if it was built with `GameActivity` support.
    pub(crate) fn game_activity_version(&self) -> Result<Option<String>> {
        match self.0.get(ANDROID_ACTIVITY) {
            Some(host) => host.game_activity_version(),
            None => Ok(None),
        }
    }

    /// Choose the crate that owns the activity, using an explicitly requested renderer to settle ties.
    fn select(&self, renderer: Option<Renderer>) -> Result<Option<&HostCrate>> {
        if self.0.len() <= 1 {
            return Ok(self.0.values().next());
        }

        let matching: Vec<_> = self
            .0
            .values()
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
                self.0.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        }
    }
}

impl HostCrate {
    /// Find the version of the `games-activity` library that this version of `android-activity` was
    /// written against. Returns `None` if it uses `NativeActivity` instead: the crate only compiles
    /// with exactly one of `native-activity` and `game-activity`.
    fn game_activity_version(&self) -> Result<Option<String>> {
        if !self.features.iter().any(|f| f == "game-activity") {
            return Ok(None);
        }

        let mut source = self.manifest_path.clone();
        source.pop();

        // The crate's build script lets this variable replace its bundled C++ sources. A relative
        // path is relative to the crate.
        if let Some(games_sdk) = std::env::var_os("ANDROID_GAMES_SDK") {
            source.push(games_sdk);
        }

        find_game_activity_version(&source).map(Some)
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

    fn hosts(crates: &[(&str, &str, &[&str])]) -> ActiveAndroidHosts {
        let mut hosts = ActiveAndroidHosts::default();
        for (name, version, features) in crates {
            let artifact = serde_json::json!({
                "package_id": format!("registry+https://github.com/rust-lang/crates.io-index#{name}@{version}"),
                "manifest_path": format!("/registry/{name}-{version}/Cargo.toml"),
                "target": {
                    "kind": ["lib"],
                    "crate_types": ["lib"],
                    "name": name.replace('-', "_"),
                    "src_path": format!("/registry/{name}-{version}/src/lib.rs"),
                    "edition": "2021",
                    "doc": true,
                    "doctest": true,
                    "test": true
                },
                "profile": {
                    "opt_level": "0",
                    "debuginfo": 2,
                    "debug_assertions": true,
                    "overflow_checks": true,
                    "test": false
                },
                "features": features,
                "filenames": [],
                "executable": null,
                "fresh": false
            });
            hosts.record(&serde_json::from_value(artifact).unwrap());
        }
        hosts
    }

    #[test]
    fn records_only_host_crates() {
        let hosts = hosts(&[
            ("wry", "0.57.0", &[]),
            ("winit-android", "0.31.0-beta.5", &[]),
            ("android-activity", "0.6.1", &["default", "native-activity"]),
        ]);

        assert_eq!(hosts.0.len(), 1);
        let host = &hosts.0[ANDROID_ACTIVITY];
        assert_eq!(host.version, Version::new(0, 6, 1));
        assert_eq!(hosts.detect(None).unwrap(), AndroidHost::NativeActivity);
    }

    #[test]
    fn keeps_newest_version() {
        let old = ("android-activity", "0.9.0", &["native-activity"][..]);
        let new = ("android-activity", "0.10.0", &["game-activity"][..]);

        for crates in [[old, new], [new, old]] {
            let hosts = hosts(&crates);
            let host = &hosts.0[ANDROID_ACTIVITY];
            assert_eq!(host.version, Version::new(0, 10, 0));
            assert_eq!(host.features, ["game-activity"]);
        }
    }

    #[test]
    fn renderer_settles_ties() {
        assert_eq!(hosts(&[]).detect(None).unwrap(), AndroidHost::Wry);

        let both = hosts(&[
            ("tao", "0.37.1", &[]),
            ("android-activity", "0.6.1", &["native-activity"]),
        ]);
        assert!(both.detect(None).is_err());
        assert_eq!(
            both.detect(Some(Renderer::Webview)).unwrap(),
            AndroidHost::Wry
        );
        assert_eq!(
            both.detect(Some(Renderer::Native)).unwrap(),
            AndroidHost::NativeActivity
        );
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
