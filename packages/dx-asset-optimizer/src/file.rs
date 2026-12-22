use anyhow::Context;
use manganis::{AssetOptions, CssModuleAssetOptions, FolderAssetOptions};
use manganis_core::{AssetVariant, CssAssetOptions, ImageAssetOptions, JsAssetOptions};
use std::path::Path;

use crate::css::{process_css_module, process_scss};
use crate::hash::output_matches_source;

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
    // find a file with the same hash, we probably already created this file in the past.
    //
    // The exception is an output that was written from a source that no longer matched the hash.
    // Hot reloading does this on purpose, and it also happens if the source is edited between
    // hashing and processing. Those outputs have a marker next to them and are processed again.
    let output_name = output_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let stale_marker = output_path.with_file_name(format!("stale.{output_name}"));
    if output_path.exists() && options.hash_suffix() && !stale_marker.exists() {
        return Ok(());
    }
    if let Some(parent) = output_path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).context("Failed to create directory")?;
        }
    }

    // Processing can be slow. Write to a temporary file first and then rename it to the final output path. If everything
    // goes well. Without this, the user could quit in the middle of processing and the file will look complete to the
    // caching system even though it is empty.
    let temp_path = output_path.with_file_name(format!("partial.{output_name}"));
    let resolved_options = resolve_asset_options(source, options.variant());

    // Processing reads the source again, so check it on both sides of that read
    let source_matches =
        || !options.hash_suffix() || output_matches_source(options, source, output_path);
    let matched_before = source_matches();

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

    let matches = matched_before && source_matches();
    if !matches {
        std::fs::write(&stale_marker, "").context("Failed to mark output file as stale")?;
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

    if matches && stale_marker.exists() {
        std::fs::remove_file(&stale_marker).context("Failed to remove stale marker")?;
    }

    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppManifest;
    use std::fs;

    fn bundled_name(source: &Path, options: AssetOptions) -> String {
        AppManifest::new("test")
            .register_asset(source, options)
            .unwrap()
            .bundled_path()
            .to_string()
    }

    /// Bundle `source` while `changed` is on disk even though it was hashed with `original`, which
    /// is what a hot reload or an edit in the middle of a build does. Then restore `original` and
    /// make sure the output is the same as one that was never mixed up.
    fn assert_restored(name: &str, options: AssetOptions, original: &[u8], changed: &[u8]) {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join(name);
        // Write to a file inside the source if it is a folder asset
        let is_folder = source.extension().is_none();
        let edited = if is_folder {
            fs::create_dir(&source).unwrap();
            source.join("nested.txt")
        } else {
            source.clone()
        };
        let read = |output: &Path| match is_folder {
            true => fs::read(output.join("nested.txt")).unwrap(),
            false => fs::read(output).unwrap(),
        };

        fs::write(&edited, original).unwrap();
        let bundled = bundled_name(&source, options);
        let expected = dir.path().join("expected").join(&bundled);
        process_file_to(&options, &source, &expected, None).unwrap();

        let output = dir.path().join("out").join(&bundled);
        fs::write(&edited, changed).unwrap();
        process_file_to(&options, &source, &output, None).unwrap();
        assert_ne!(read(&output), read(&expected), "{name}");

        fs::write(&edited, original).unwrap();
        assert_eq!(bundled_name(&source, options), bundled, "{name}");
        process_file_to(&options, &source, &output, None).unwrap();
        assert_eq!(read(&output), read(&expected), "{name}");
    }

    fn png(color: u8) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([color, 0, 0, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn stale_outputs_are_replaced() {
        let unknown = AssetOptions::builder().into_asset_options();
        let red = b".a { color: red; }";
        let blue = b".a { color: blue; }";

        assert_restored("a.css", unknown, red, blue);
        assert_restored(
            "a.css",
            AssetOptions::css_module().into_asset_options(),
            red,
            blue,
        );
        assert_restored("a.scss", unknown, red, blue);
        assert_restored("a.js", unknown, b"let a = 1;", b"let a = 2;");
        assert_restored("a.json", unknown, b"[1]", b"[2]");
        assert_restored("a.png", unknown, &png(0), &png(255));
        assert_restored("a.txt", unknown, b"one", b"two");
        assert_restored("folder", unknown, b"one", b"two");
    }

    #[test]
    fn matching_outputs_are_reused() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        fs::write(&source, "source").unwrap();
        let options = AssetOptions::builder().into_asset_options();
        let output = dir.path().join(bundled_name(&source, options));

        process_file_to(&options, &source, &output, None).unwrap();
        fs::write(&output, "cached").unwrap();
        process_file_to(&options, &source, &output, None).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "cached");
    }

    /// The source changes after processing has started, using a stand in for esbuild that edits it
    #[cfg(unix)]
    #[test]
    fn source_changed_while_processing_is_replaced() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.js");
        fs::write(&source, "let a = 1;").unwrap();
        let options = AssetOptions::js().into_asset_options();
        let output = dir.path().join(bundled_name(&source, options));

        let esbuild = dir.path().join("esbuild");
        fs::write(
            &esbuild,
            "#!/bin/sh\nprintf 'let a = 2;' > \"$1\"\ncp \"$1\" \"${2#--outfile=}\"\n",
        )
        .unwrap();
        fs::set_permissions(&esbuild, fs::Permissions::from_mode(0o755)).unwrap();

        process_file_to(&options, &source, &output, Some(&esbuild)).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "let a = 2;");

        fs::write(&source, "let a = 1;").unwrap();
        process_file_to(&options, &source, &output, None).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "let a = 1;");
    }
}
