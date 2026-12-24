//! Utilities for creating hashed paths to assets in Manganis. This module defines [`AssetHash`] which is used to create a hashed path to an asset in both the CLI and the macro.

use std::{
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

use crate::{
    css::hash_scss,
    file::{ResolvedAssetType, resolve_asset_options},
    js::hash_js,
};
use manganis::{AssetOptions, BundledAsset};
use manganis_core::create_module_hash;

/// The opaque hash type manganis uses to identify assets. Each time an asset or asset options change, this hash will
/// change. This hash is included in the URL of the bundled asset for cache busting.
struct AssetHash {
    /// We use a wrapper type here to hide the exact size of the hash so we can switch to a sha hash in a minor version bump
    hash: [u8; 8],
}

impl AssetHash {
    /// Create a new asset hash
    const fn new(hash: u64) -> Self {
        Self {
            hash: hash.to_le_bytes(),
        }
    }

    /// Get the hash bytes
    pub const fn bytes(&self) -> &[u8] {
        &self.hash
    }

    /// Create a new asset hash for a file. The input file to this function should be fully resolved
    pub fn hash_file_contents(
        options: &AssetOptions,
        file_path: impl AsRef<Path>,
    ) -> anyhow::Result<AssetHash> {
        hash_file(options, file_path.as_ref())
    }
}

/// Process a specific file asset with the given options reading from the source and writing to the output path
fn hash_file(options: &AssetOptions, source: &Path) -> anyhow::Result<AssetHash> {
    // Create a hasher
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    options.hash(&mut hash);
    // Distinct sandbox links with identical initial contents can diverge during hot reload.
    if source.is_relative() && options.hash_suffix() {
        source.hash(&mut hash);
        // A link can also change kind without changing its name or options.
        std::fs::metadata(source)?.is_dir().hash(&mut hash);
    }

    // Hash the version of the CLI
    hash.write(env!("CARGO_PKG_VERSION").as_bytes());
    hash_file_with_options(options, source, &mut hash)?;

    let hash = hash.finish();
    Ok(AssetHash::new(hash))
}

/// Process a specific file asset with additional options
pub(crate) fn hash_file_with_options(
    options: &AssetOptions,
    source: &Path,
    hasher: &mut impl Hasher,
) -> anyhow::Result<()> {
    let resolved_options = resolve_asset_options(source, options.variant());

    match &resolved_options {
        // Scss and JS can import files during the bundling process. We need to hash
        // both the files themselves and any imports they have
        ResolvedAssetType::Scss(options) => {
            hash_scss(options, source, hasher)?;
        }

        ResolvedAssetType::Js(options) => {
            hash_js(options, source, hasher)?;
        }

        // Css modules scope their class names with a hash of the source path, so the processed
        // output changes when the file moves even if its contents don't
        ResolvedAssetType::CssModule(_) => {
            hasher.write(create_module_hash(source).as_bytes());
            hash_file_contents(source, hasher)?;
        }

        // Otherwise, we can just hash the file contents
        ResolvedAssetType::Css(_)
        | ResolvedAssetType::Image(_)
        | ResolvedAssetType::Json
        | ResolvedAssetType::File => {
            hash_file_contents(source, hasher)?;
        }

        // A sandbox link keeps its name when retargeted. Include the tree layout and
        // boundaries, independent of the host filesystem's directory iteration order.
        ResolvedAssetType::Folder(_) if source.is_relative() => {
            let mut entries = std::fs::read_dir(source)?.collect::<std::io::Result<Vec<_>>>()?;
            entries.sort_by_cached_key(|entry| entry.file_name());
            entries.len().hash(hasher);
            let child_options = AssetOptions::builder()
                .with_hash_suffix(false)
                .into_asset_options();
            for entry in entries {
                let path = entry.path();
                entry.file_name().hash(hasher);
                std::fs::metadata(&path)?.is_dir().hash(hasher);
                hasher.write(hash_file(&child_options, &path)?.bytes());
            }
        }

        // Keep existing absolute-path hashes unchanged.
        ResolvedAssetType::Folder(_) => {
            for file in std::fs::read_dir(source)?.flatten() {
                let path = file.path();
                hash_file_with_options(
                    // We can't reuse the options here since they contain the source variant which no
                    // longer applies to the nested files
                    //
                    // We don't hash nested files either since we assume the parent here is already being hashed
                    // (or being opted out of hashing)
                    &AssetOptions::builder()
                        .with_hash_suffix(false)
                        .into_asset_options(),
                    &path,
                    hasher,
                )?;
            }
        }
    }

    Ok(())
}

pub(crate) fn hash_file_contents(source: &Path, hasher: &mut impl Hasher) -> anyhow::Result<()> {
    // Otherwise, open the file to get its contents
    let mut file = std::fs::File::open(source)?;

    // We add a hash to the end of the file so it is invalidated when the bundled version of the file changes
    // The hash includes the file contents, the options, and the version of manganis. From the macro, we just
    // know the file contents, so we only include that hash
    let mut buffer = [0; 8192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.write(&buffer[..read]);
    }
    Ok(())
}

/// Add a hash to the asset, or log an error if it fails
pub fn add_hash_to_asset(asset: &mut BundledAsset) {
    let source = asset.absolute_source_path();
    match AssetHash::hash_file_contents(asset.options(), source) {
        Ok(hash) => {
            let options = *asset.options();

            // Set the bundled path to the source path with the hash appended before the extension
            let source_path = PathBuf::from(source);
            let Some(file_name) = source_path.file_name() else {
                tracing::error!("Failed to get file name from path: {source}");
                return;
            };

            // The output extension path is the extension set by the options
            // or the extension of the source file if we don't recognize the file
            let mut ext = asset.options().extension().map(Into::into).or_else(|| {
                source_path
                    .extension()
                    .map(|ext| ext.to_string_lossy().to_string())
            });

            // Rewrite scss as css
            if let Some("scss" | "sass") = ext.as_deref() {
                ext = Some("css".to_string());
            }

            let hash = hash.bytes();
            let hash = hash
                .iter()
                .map(|byte| format!("{byte:x}"))
                .collect::<String>();
            let file_stem = source_path.file_stem().unwrap_or(file_name);
            let mut bundled_path = if asset.options().hash_suffix() {
                PathBuf::from(format!("{}-dxh{hash}", file_stem.to_string_lossy()))
            } else {
                PathBuf::from(file_stem)
            };

            if let Some(ext) = ext {
                // Push the extension to the bundled path. There may be multiple extensions (e.g. .js.map)
                // with one left after the file_stem is extracted above so we need to push the extension
                // instead of setting it
                bundled_path.as_mut_os_string().push(format!(".{ext}"));
            }

            let bundled_path = bundled_path.to_string_lossy().to_string();

            *asset = BundledAsset::new(source, &bundled_path, options);
        }
        Err(err) => {
            tracing::error!("Failed to hash asset {source}: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_folder_and_file_at_the_same_path_have_distinct_outputs() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        let path = dir.path().strip_prefix(&cwd).unwrap().join("asset");
        let options = AssetOptions::builder().into_asset_options();
        std::fs::write(&path, 0usize.to_ne_bytes()).unwrap();
        let file = hash_file(&options, &path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let folder = hash_file(&options, &path).unwrap();
        assert_ne!(file.bytes(), folder.bytes());
    }

    #[test]
    fn equal_sandbox_assets_have_independent_reload_destinations() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        let root = dir.path().strip_prefix(&cwd).unwrap();
        let assets = ["a", "b"].map(|name| {
            let folder = root.join(name);
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join("logo.svg");
            std::fs::write(&path, "<svg/>").unwrap();
            let mut asset = manganis::macro_helpers::create_bundled_asset(
                path.to_str().unwrap(),
                AssetOptions::builder().into_asset_options(),
            );
            add_hash_to_asset(&mut asset);
            asset
        });
        assert_ne!(assets[0].bundled_path(), assets[1].bundled_path());
    }

    #[test]
    fn sandbox_folder_hash_includes_nested_names_and_not_creation_order() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        let root = dir.path().strip_prefix(&cwd).unwrap();
        let folder = root.join("icons");
        let hash = |children: [&str; 2]| {
            std::fs::create_dir_all(folder.join("small")).unwrap();
            for child in children {
                std::fs::write(folder.join("small").join(child), "same bytes").unwrap();
            }
            let hash = hash_file(&AssetOptions::builder().into_asset_options(), &folder).unwrap();
            std::fs::remove_dir_all(&folder).unwrap();
            hash
        };
        let first = hash(["old.txt", "shared.txt"]);
        let renamed = hash(["new.txt", "shared.txt"]);
        let reordered = hash(["shared.txt", "old.txt"]);
        assert_ne!(first.bytes(), renamed.bytes());
        assert_eq!(first.bytes(), reordered.bytes());
    }

    #[test]
    fn css_module_hash_depends_on_source_path() {
        let dir = tempfile::tempdir().unwrap();
        let css = ".button { color: red; }";
        let old = dir.path().join("old/style.css");
        let new = dir.path().join("new/style.css");
        for path in [&old, &new] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, css).unwrap();
        }

        let options = AssetOptions::css_module().into_asset_options();
        let old_hash = AssetHash::hash_file_contents(&options, &old).unwrap();
        let new_hash = AssetHash::hash_file_contents(&options, &new).unwrap();
        assert_ne!(old_hash.bytes(), new_hash.bytes());

        let options = AssetOptions::css().into_asset_options();
        let old_hash = AssetHash::hash_file_contents(&options, &old).unwrap();
        let new_hash = AssetHash::hash_file_contents(&options, &new).unwrap();
        assert_eq!(old_hash.bytes(), new_hash.bytes());
    }
}
