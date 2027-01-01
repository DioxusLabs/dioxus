use dx_asset_optimizer::{process_file_to, reprocess_file_to};
use manganis::AssetOptions;
use std::path::{Path, PathBuf};

pub(super) struct AssetCache {
    reload_marker_dir: PathBuf,
}

impl AssetCache {
    pub(super) fn new(platform_dir: &Path) -> Self {
        Self {
            reload_marker_dir: platform_dir.join(".reloaded-assets"),
        }
    }

    pub(super) fn reload(
        &self,
        options: &AssetOptions,
        source: &Path,
        output: &Path,
        esbuild: Option<&Path>,
    ) -> anyhow::Result<()> {
        if options.hash_suffix()
            && let Some(name) = output.file_name()
        {
            std::fs::create_dir_all(&self.reload_marker_dir)?;
            std::fs::write(self.reload_marker_dir.join(name), [])?;
        }
        reprocess_file_to(options, source, output, esbuild)
    }

    pub(super) fn process(
        &self,
        options: &AssetOptions,
        source: &Path,
        output: &Path,
        esbuild: Option<&Path>,
    ) -> anyhow::Result<()> {
        if options.hash_suffix()
            && let Some(name) = output.file_name()
            && self.reload_marker_dir.join(name).try_exists()?
        {
            reprocess_file_to(options, source, output, esbuild)?;
            std::fs::remove_file(self.reload_marker_dir.join(name))?;
            return Ok(());
        }
        process_file_to(options, source, output, esbuild)
    }
}

#[test]
fn restarting_after_a_reload_does_not_reuse_modified_hashed_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("icons");
    let output = dir.path().join("public/assets/icons-dxh123");
    std::fs::create_dir(&source).unwrap();
    let icon = source.join("icon.txt");
    let options = AssetOptions::builder().into_asset_options();
    let cache = AssetCache::new(dir.path());
    std::fs::write(&icon, "original").unwrap();
    cache.process(&options, &source, &output, None).unwrap();
    std::fs::write(&icon, "changed").unwrap();
    cache.reload(&options, &source, &output, None).unwrap();
    assert_eq!(std::fs::read(output.join("icon.txt")).unwrap(), b"changed");

    std::fs::write(&icon, "original").unwrap();
    AssetCache::new(dir.path())
        .process(&options, &source, &output, None)
        .unwrap();
    assert_eq!(std::fs::read(output.join("icon.txt")).unwrap(), b"original");
}
