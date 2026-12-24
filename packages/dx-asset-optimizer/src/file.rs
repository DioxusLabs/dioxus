use anyhow::Context;
use manganis::{AssetOptions, CssModuleAssetOptions, FolderAssetOptions};
use manganis_core::{AssetVariant, CssAssetOptions, ImageAssetOptions, JsAssetOptions};
use std::path::Path;

use crate::css::{process_css_module, process_scss};

use super::{
    css::process_css, folder::process_folder, image::process_image, js::process_js,
    json::process_json,
};

/// Process a specific file asset with the given options reading from the source and writing to the output path
pub fn process_file_to(
    options: &AssetOptions,
    source: &Path,
    output_path: &Path,
    esbuild_path: Option<&Path>,
) -> anyhow::Result<()> {
    // If the file already exists and this is a hashed asset, then we must have a file
    // with the same hash already. The hash has the file contents and options, so if we
    // find a file with the same hash, we probably already created this file in the past
    if output_path.exists() && options.hash_suffix() {
        return Ok(());
    }
    reprocess_file_to(options, source, output_path, esbuild_path)
}

/// Rebuild an asset even when hot reload reuses an existing hashed output path.
pub fn reprocess_file_to(
    options: &AssetOptions,
    source: &Path,
    output_path: &Path,
    esbuild_path: Option<&Path>,
) -> anyhow::Result<()> {
    if let Some(parent) = output_path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).context("Failed to create directory")?;
        }
    }

    // Processing can be slow. Write to a temporary file first and then rename it to the final output path. If everything
    // goes well. Without this, the user could quit in the middle of processing and the file will look complete to the
    // caching system even though it is empty.
    let resolved_options = resolve_asset_options(source, options.variant());
    // Never reuse children left by an interrupted folder build: their names aren't hashed.
    let staging;
    let temp_path = if matches!(resolved_options, ResolvedAssetType::Folder(_)) {
        staging = tempfile::tempdir_in(output_path.parent().unwrap_or(Path::new(".")))?;
        staging.path().join("folder")
    } else {
        output_path.with_file_name(format!(
            "partial.{}",
            output_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        ))
    };

    match &resolved_options {
        ResolvedAssetType::Css(options) => {
            process_css(options, source, &temp_path)?;
        }
        ResolvedAssetType::CssModule(options) => {
            process_css_module(options, source, &temp_path)?;
        }
        ResolvedAssetType::Scss(options) => {
            process_scss(options, source, &temp_path)?;
        }
        ResolvedAssetType::Js(options) => {
            process_js(options, source, &temp_path, esbuild_path)?;
        }
        ResolvedAssetType::Image(options) => {
            process_image(options, source, &temp_path)?;
        }
        ResolvedAssetType::Json => {
            process_json(source, &temp_path)?;
        }
        ResolvedAssetType::Folder(_) => {
            process_folder(source, &temp_path, esbuild_path)?;
        }
        ResolvedAssetType::File => {
            let source_file = std::fs::File::open(source)?;
            let mut reader = std::io::BufReader::new(source_file);
            let output_file = std::fs::File::create(&temp_path)?;
            let mut writer = std::io::BufWriter::new(output_file);
            std::io::copy(&mut reader, &mut writer).with_context(|| {
                format!(
                    "Failed to write file to output location: {}",
                    temp_path.display()
                )
            })?;
        }
    }

    // Remove the existing output file if it exists
    if output_path.exists() {
        if output_path.is_file() {
            std::fs::remove_file(output_path).context("Failed to remove previous output file")?;
        } else if output_path.is_dir() {
            std::fs::remove_dir_all(output_path)
                .context("Failed to remove previous output file")?;
        }
    }

    // If everything was successful, rename the temp file to the final output path
    std::fs::rename(temp_path, output_path)
        .with_context(|| format!("Failed to rename output file to: {}", output_path.display()))?;

    Ok(())
}

#[test]
fn deleting_an_explicit_folder_does_not_empty_the_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("icons");
    let output = dir.path().join("bundle/icons");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("logo.txt"), "original").unwrap();
    let options = AssetOptions::folder().into_asset_options();
    process_file_to(&options, &source, &output, None).unwrap();
    std::fs::remove_dir_all(&source).unwrap();
    assert!(reprocess_file_to(&options, &source, &output, None).is_err());
    assert_eq!(std::fs::read(output.join("logo.txt")).unwrap(), b"original");
}

#[test]
fn hot_reload_replaces_a_hashed_folder_at_its_original_path() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("icons");
    let output = dir.path().join("icons-dxh123");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("old.txt"), "old").unwrap();
    let options = AssetOptions::builder().into_asset_options();
    process_file_to(&options, &source, &output, None).unwrap();
    std::fs::remove_file(source.join("old.txt")).unwrap();
    // A failed prior attempt created a directory where this version needs a file.
    std::fs::create_dir_all(dir.path().join("partial.icons-dxh123/new.txt")).unwrap();
    std::fs::write(source.join("new.txt"), "new").unwrap();
    reprocess_file_to(&options, &source, &output, None).unwrap();
    assert!(!output.join("old.txt").exists());
    assert_eq!(
        std::fs::read_to_string(output.join("new.txt")).unwrap(),
        "new"
    );
}

pub(crate) enum ResolvedAssetType {
    /// An image asset
    Image(ImageAssetOptions),
    /// A css asset
    Css(CssAssetOptions),
    /// A css module asset
    CssModule(CssModuleAssetOptions),
    /// A SCSS asset
    Scss(CssAssetOptions),
    /// A javascript asset
    Js(JsAssetOptions),
    /// A json asset
    Json,
    /// A folder asset
    Folder(FolderAssetOptions),
    /// A generic file
    File,
}

pub(crate) fn resolve_asset_options(source: &Path, options: &AssetVariant) -> ResolvedAssetType {
    match options {
        AssetVariant::Image(image) => ResolvedAssetType::Image(*image),
        AssetVariant::Css(css) => ResolvedAssetType::Css(*css),
        AssetVariant::CssModule(css) => ResolvedAssetType::CssModule(*css),
        AssetVariant::Js(js) => ResolvedAssetType::Js(*js),
        AssetVariant::Folder(folder) => ResolvedAssetType::Folder(*folder),
        AssetVariant::Unknown => resolve_unknown_asset_options(source),
        _ => {
            tracing::warn!(
                "Unknown asset options... you may need to update the Dioxus CLI. Defaulting to a generic file: {:?}",
                options
            );
            resolve_unknown_asset_options(source)
        }
    }
}

fn resolve_unknown_asset_options(source: &Path) -> ResolvedAssetType {
    match source.extension().map(|e| e.to_string_lossy()).as_deref() {
        Some("scss" | "sass") => ResolvedAssetType::Scss(CssAssetOptions::default()),
        Some("css") => ResolvedAssetType::Css(CssAssetOptions::default()),
        Some("js") => ResolvedAssetType::Js(JsAssetOptions::default()),
        Some("json") => ResolvedAssetType::Json,
        Some("jpg" | "jpeg" | "png" | "webp" | "avif") => {
            ResolvedAssetType::Image(ImageAssetOptions::default())
        }
        _ if source.is_dir() => ResolvedAssetType::Folder(FolderAssetOptions::default()),
        _ => ResolvedAssetType::File,
    }
}
