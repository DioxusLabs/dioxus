//! Detects which crate hosts the app's Android activity, so that `dx` can generate a matching
//! `MainActivity`.
//!
//! The renderer isn't enough to decide this: a native app might use `NativeActivity` or
//! `GameActivity`. Instead we look at the crates that cargo reports compiling for the app.

use crate::{Renderer, Result};
use anyhow::{Context, bail};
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
    /// An activity containing a `RustView`, implemented by `windo-android-view` or by the app.
    RustView,
}

const TAO: &str = "tao";
const ANDROID_ACTIVITY: &str = "android-activity";
const WINDO_ANDROID_VIEW: &str = "windo-android-view";
/// This needs the matching version of its Java library. It isn't a host crate, because an app can use it
/// for some of its views in an activity that another crate owns.
const ANDROID_VIEW: &str = "android-view";
/// The Maven Central module containing the Java half of `android-view`. Each release has the same
/// version as the crate.
const RUST_VIEW_MODULE: &str = "com.nicoburns:rustview";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Crates that own the app's activity.
const HOST_CRATES: [&str; 3] = [TAO, ANDROID_ACTIVITY, WINDO_ANDROID_VIEW];

/// The host and view crates that were compiled in a build, by name. If there are several versions of
/// a crate, only the newest is kept.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActiveAndroidHosts(BTreeMap<String, HostCrate>);

#[derive(Debug, Clone)]
struct HostCrate {
    name: String,
    version: Version,
    features: Vec<String>,
    manifest_path: PathBuf,
    package_id: String,
}

impl ActiveAndroidHosts {
    /// Record a compiled crate if it affects the activity or its Java dependencies.
    pub(crate) fn record(&mut self, artifact: &Artifact) {
        let id = Kid::from(PackageId {
            repr: artifact.package_id.repr.clone(),
        });
        if !HOST_CRATES.contains(&id.name()) && id.name() != ANDROID_VIEW {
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
                    package_id: artifact.package_id.repr.clone(),
                };
                self.0.insert(host.name.clone(), host);
            }
        }
    }

    /// Work out which activity to generate.
    pub(crate) fn detect(&self, renderer: Option<Renderer>) -> Result<AndroidHost> {
        let Some(host) = self.select(renderer)? else {
            return Ok(match self.0.contains_key(ANDROID_VIEW) {
                true => AndroidHost::RustView,
                false => AndroidHost::Wry,
            });
        };

        match host.name.as_str() {
            TAO => Ok(AndroidHost::Wry),
            ANDROID_ACTIVITY => Ok(match host.game_activity_version()? {
                Some(version) => AndroidHost::GameActivity { version },
                None => AndroidHost::NativeActivity,
            }),
            _ => Ok(AndroidHost::RustView),
        }
    }

    /// The `games-activity` version that the app needs, if it was built with `GameActivity` support.
    pub(crate) fn game_activity_version(&self) -> Result<Option<String>> {
        match self.0.get(ANDROID_ACTIVITY) {
            Some(host) => host.game_activity_version(),
            None => Ok(None),
        }
    }

    /// The Java half of `android-view`: the same version from Maven Central if the crate is from
    /// crates.io, or the commit that `Cargo.lock` resolved from JitPack if it's a git dependency on
    /// GitHub. This is an error if the crate is active but has any other source.
    pub(crate) fn rust_view_library(&self, lockfile: &str) -> Result<Option<JavaLibrary>> {
        self.0
            .get(ANDROID_VIEW)
            .map(|krate| {
                krate.rust_view_library(lockfile).with_context(|| {
                    format!(
                        "Can't add the Java library for `{ANDROID_VIEW}` automatically. Make sure that \
                        it's in `gradle_dependencies` in the [android] section of your Dioxus.toml"
                    )
                })
            })
            .transpose()
    }

    /// Choose the crate that owns the activity, using an explicitly requested renderer to settle ties.
    fn select(&self, renderer: Option<Renderer>) -> Result<Option<&HostCrate>> {
        let hosts: Vec<_> = self
            .0
            .values()
            .filter(|host| HOST_CRATES.contains(&host.name.as_str()))
            .collect();
        if hosts.len() <= 1 {
            return Ok(hosts.first().copied());
        }

        let matching: Vec<_> = hosts
            .iter()
            .filter(|host| match renderer {
                Some(Renderer::Webview) => host.name == TAO,
                Some(Renderer::Native) => host.name != TAO,
                _ => true,
            })
            .collect();

        match matching.as_slice() {
            [host] => Ok(Some(**host)),
            _ => bail!(
                "Multiple crates that can host an Android activity are active: {}. Disable the ones you \
                don't need, pick one with `--renderer`, or set `android_main_activity` in the \
                [application] section of your Dioxus.toml.",
                hosts
                    .iter()
                    .map(|host| host.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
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

    fn rust_view_library(&self, lockfile: &str) -> Result<JavaLibrary> {
        // Package IDs look like `git+https://github.com/owner/repo?branch=main#name@0.1.0`. The lock
        // file has the same URL followed by the commit.
        let source = self.package_id.split('#').next().unwrap_or_default();
        if source == CRATES_IO {
            return Ok(JavaLibrary {
                module: RUST_VIEW_MODULE.to_string(),
                version: self.version.to_string(),
            });
        }
        let (owner, repo) =
            github_repo(source).context("It isn't from crates.io or a git dependency on GitHub")?;

        let lockfile: toml::Table =
            toml::from_str(lockfile).context("Failed to parse Cargo.lock")?;
        let commit = lockfile
            .get("package")
            .and_then(|packages| packages.as_array())
            .into_iter()
            .flatten()
            .filter(|package| package.get("name").and_then(|n| n.as_str()) == Some(&self.name))
            .filter_map(|package| package.get("source")?.as_str()?.split_once('#'))
            .find_map(|(url, commit)| (url == source).then_some(commit))
            .context("Its commit isn't in Cargo.lock")?;

        Ok(JavaLibrary {
            module: format!("com.github.{owner}:{repo}"),
            // JitPack's short form of a commit
            version: commit.chars().take(10).collect(),
        })
    }
}

/// A Java library in a Maven repository.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct JavaLibrary {
    /// The group and artifact, e.g. `com.github.owner:repo`.
    pub(crate) module: String,
    pub(crate) version: String,
}

fn github_repo(source: &str) -> Option<(&str, &str)> {
    let path = ["git+https://github.com/", "git+ssh://git@github.com/"]
        .iter()
        .find_map(|prefix| source.strip_prefix(prefix))?;
    let path = path.split('?').next()?.trim_end_matches('/');
    let (owner, repo) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    Some((owner, repo))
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
        hosts_from(CRATES_IO, crates)
    }

    fn hosts_from(source: &str, crates: &[(&str, &str, &[&str])]) -> ActiveAndroidHosts {
        let mut hosts = ActiveAndroidHosts::default();
        for (name, version, features) in crates {
            let artifact = serde_json::json!({
                "package_id": format!("{source}#{name}@{version}"),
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
    fn view_crates() {
        let view = ("android-view", "0.1.0", &[][..]);
        assert_eq!(hosts(&[view]).detect(None).unwrap(), AndroidHost::RustView);
        assert_eq!(
            hosts(&[view, ("tao", "0.37.1", &[])]).detect(None).unwrap(),
            AndroidHost::Wry
        );
        assert_eq!(
            hosts(&[view, ("windo-android-view", "0.1.0", &[])])
                .detect(None)
                .unwrap(),
            AndroidHost::RustView
        );
    }

    #[test]
    fn finds_released_java_library() {
        let view = ("android-view", "0.2.0-beta.1", &[][..]);
        assert_eq!(
            hosts(&[view]).rust_view_library("").unwrap(),
            Some(JavaLibrary {
                module: "com.nicoburns:rustview".to_string(),
                version: "0.2.0-beta.1".to_string(),
            })
        );
        assert!(
            hosts_from("path+file:///android-view", &[view])
                .rust_view_library("")
                .is_err()
        );
        assert_eq!(hosts(&[]).rust_view_library("").unwrap(), None);
    }

    #[test]
    fn finds_locked_java_library() {
        let hosts = hosts_from(
            "git+https://github.com/owner/repo.git?branch=main",
            &[("android-view", "0.1.0", &[])],
        );
        let lockfile = |query: &str| {
            format!(
                "[[package]]\nname = \"android-view\"\nversion = \"0.1.0\"\n\
                source = \"git+https://github.com/owner/repo.git{query}#681141c669de992af9107760501d06120c5f4b4b\"\n"
            )
        };

        assert_eq!(
            hosts.rust_view_library(&lockfile("?branch=main")).unwrap(),
            Some(JavaLibrary {
                module: "com.github.owner:repo".to_string(),
                version: "681141c669".to_string(),
            })
        );
        assert!(hosts.rust_view_library(&lockfile("?branch=other")).is_err());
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
