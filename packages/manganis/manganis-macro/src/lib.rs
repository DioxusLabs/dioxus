#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

use std::path::{Component, Path, PathBuf};

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{ToTokens, quote};
use syn::{
    ItemStruct,
    parse::{Parse, ParseStream},
    parse_macro_input,
};

pub(crate) mod asset;
pub(crate) mod css_module;
pub(crate) mod ffi;
pub(crate) mod linker;

use crate::css_module::{CssModuleAttribute, expand_css_module_struct};

/// The asset macro collects assets that will be included in the final binary
///
/// # Files
///
/// The file builder collects an arbitrary file.
/// ```rust
/// # use manganis::{asset, Asset};
/// const _: Asset = asset!("/assets/asset.txt");
/// ```
///
/// # Images
///
/// You can collect images which will be automatically optimized with the image builder:
/// ```rust
/// # use manganis::{asset, Asset};
/// const _: Asset = asset!("/assets/image.png");
/// ```
/// Resize the image at compile time to make the assets file size smaller:
/// ```rust
/// # use manganis::{asset, Asset, AssetOptions, ImageSize};
/// const _: Asset = asset!("/assets/image.png", AssetOptions::image().with_size(ImageSize::Manual { width: 52, height: 52 }));
/// ```
/// Or convert the image at compile time to a web friendly format:
/// ```rust
/// # use manganis::{asset, Asset, AssetOptions, ImageSize, ImageFormat};
/// const _: Asset = asset!("/assets/image.png", AssetOptions::image().with_format(ImageFormat::Avif));
/// ```
/// You can mark images as preloaded to make them load faster in your app
/// ```rust
/// # use manganis::{asset, Asset, AssetOptions};
/// const _: Asset = asset!("/assets/image.png", AssetOptions::image().with_preload(true));
/// ```
///
/// # Path resolution
///
/// Paths are resolved relative to the current file if they begin with either `.` or `..`.
/// ```rust
/// # use manganis::{asset, Asset};
/// const _: Asset = asset!("./asset.txt");
/// const _: Asset = asset!("../assets/asset.txt");
/// ```
/// If a path points to within the output directory, the full path is used.
/// The output directory is the value of the `OUT_DIR` environment variable.
/// ```rust, ignore
/// const _: Asset = asset!(concat!(env!("OUT_DIR"), "/generated-asset.txt"));
/// ```
/// Otherwise, paths are resolved relative to the crate root.
/// Leading `/` characters are ignored.
/// ```rust
/// # use manganis::{asset, Asset};
/// const _: Asset = asset!("assets/asset.txt");
/// const _: Asset = asset!("/assets/asset.txt");
/// ```
///
/// For symlink trees, set `MANGANIS_ASSET_ROOT` at compile time and run `dx` from that
/// directory. Assets are then recorded relative to the root without following asset symlinks.
#[proc_macro]
pub fn asset(input: TokenStream) -> TokenStream {
    let asset = parse_macro_input!(input as asset::AssetParser);

    quote! { #asset }.into_token_stream().into()
}

/// Resolve an asset at compile time, returning `None` if the asset does not exist.
///
/// This behaves like the `asset!` macro when the asset can be resolved, but mirrors
/// [`option_env!`](core::option_env) by returning an `Option` instead of emitting a compile error
/// when the asset is missing.
///
/// ```rust
/// # use manganis::{asset, option_asset, Asset};
/// const REQUIRED: Asset = asset!("/assets/style.css");
/// const OPTIONAL: Option<Asset> = option_asset!("/assets/maybe.css");
/// ```
#[proc_macro]
pub fn option_asset(input: TokenStream) -> TokenStream {
    let asset = parse_macro_input!(input as asset::AssetParser);

    asset.expand_option_tokens().into()
}

/// Generate type-safe styles with scoped CSS class names.
///
/// The `css_module` attribute macro creates scoped CSS modules that prevent class name collisions
/// by making each class globally unique. It expands the annotated struct to provide type-safe
/// identifiers for your CSS classes, allowing you to reference styles in your Rust code with
/// compile-time guarantees.
///
/// # Syntax
///
/// The `css_module` attribute takes:
/// - The asset path. Uses the same rules for resolution as `asset!`.
/// - Optional `AssetOptions` to configure the processing of your CSS module.
///
/// It must be applied to a unit struct:
/// ```rust, ignore
/// #[css_module("/assets/my-styles.css")]
/// struct Styles;
///
/// #[css_module("/assets/my-styles.css", AssetOptions::css_module().with_minify(true))]
/// struct Styles;
/// ```
///
/// # Generation
///
/// The `css_module` attribute macro does two things:
/// - It generates an asset and automatically inserts it as a stylesheet link in the document.
/// - It expands the annotated struct with snake-case associated constants for your CSS class names.
///
/// ```rust, ignore
/// // This macro usage:
/// #[css_module("/assets/mycss.css")]
/// struct Styles;
///
/// // Will expand the struct to (simplified):
/// struct Styles {}
///
/// impl Styles {
///     // Snake-cased class names can be accessed like this:
///     pub const your_class: &str = "your_class-a1b2c3";
/// }
/// ```
///
/// # CSS Class Name Scoping
///
/// **The macro only processes CSS class selectors (`.class-name`).** Other selectors like IDs (`#id`),
/// element selectors (`div`, `p`), attribute selectors, etc. are left unchanged and not exposed as
/// Rust constants.
///
/// The macro collects all class selectors in your CSS file and transforms them to be globally unique
/// by appending a hash. For example, `.myClass` becomes `.myClass-a1b2c3` where `a1b2c3` is a hash
/// of the file path.
///
/// Class names are converted to snake_case for the Rust constants. For example:
/// - `.fooBar` becomes `Styles::foo_bar`
/// - `.my-class` becomes `Styles::my_class`
///
/// To prevent a class from being scoped, wrap it in `:global()`:
/// ```css
/// /* This class will be scoped */
/// .my-class { color: blue; }
///
/// /* This class will NOT be scoped (no hash added) */
/// :global(.global-class) { color: red; }
///
/// /* Element selectors and other CSS remain unchanged */
/// div { margin: 0; }
/// #my-id { padding: 10px; }
/// ```
///
/// # Using Multiple CSS Modules
///
/// Multiple `css_module` attributes can be used in the same scope by applying them to different structs:
/// ```rust, ignore
/// // First CSS module
/// #[css_module("/assets/styles1.css")]
/// struct Styles;
///
/// // Second CSS module with a different struct name
/// #[css_module("/assets/styles2.css")]
/// struct OtherStyles;
///
/// // Access classes from both:
/// rsx! {
///     div { class: Styles::container }
///     div { class: OtherStyles::button }
/// }
/// ```
///
/// # Asset Options
///
/// Similar to the `asset!()` macro, you can pass optional `AssetOptions` to configure processing:
/// ```rust, ignore
/// #[css_module(
///     "/assets/mycss.css",
///     AssetOptions::css_module()
///         .with_minify(true)
///         .with_preload(false)
/// )]
/// struct Styles;
/// ```
///
/// # Example
///
/// First create a CSS file:
/// ```css
/// /* assets/styles.css */
///
/// .container {
///     padding: 20px;
/// }
///
/// .button {
///     background-color: #373737;
/// }
///
/// :global(.global-text) {
///     font-weight: bold;
/// }
/// ```
///
/// Then use the `css_module` attribute:
/// ```rust, ignore
/// use dioxus::prelude::*;
///
/// fn app() -> Element {
///     #[css_module("/assets/styles.css")]
///     struct Styles;
///
///     rsx! {
///         div { class: Styles::container,
///             button { class: Styles::button, "Click me" }
///             span { class: Styles::global_text, "This uses global class" }
///         }
///     }
/// }
/// ```
#[proc_macro_attribute]
pub fn css_module(input: TokenStream, item: TokenStream) -> TokenStream {
    let attribute = parse_macro_input!(input as CssModuleAttribute);
    let item_struct = parse_macro_input!(item as ItemStruct);
    let mut tokens = proc_macro2::TokenStream::new();
    expand_css_module_struct(&mut tokens, &attribute, &item_struct);
    tokens.into()
}

/// Generate FFI bindings between Rust and native platforms (Swift/Kotlin)
///
/// This attribute macro parses an `extern "Swift"` or `extern "Kotlin"` block and generates:
/// 1. Opaque type wrappers for foreign types
/// 2. Function implementations with direct JNI/ObjC bindings
/// 3. Linker metadata for the CLI to compile the native source
///
/// # Syntax
///
/// ```rust,ignore
/// #[manganis::ffi("/src/ios")]
/// extern "Swift" {
///     pub type GeolocationPlugin;
///     pub fn get_position(this: &GeolocationPlugin, high_accuracy: bool) -> Option<String>;
/// }
///
/// #[manganis::ffi("/src/android")]
/// extern "Kotlin" {
///     pub type GeolocationPlugin;
///     pub fn get_position(this: &GeolocationPlugin, high_accuracy: bool) -> Option<String>;
/// }
/// ```
///
/// # Path Parameter
///
/// The path in the attribute specifies the native source folder relative to `CARGO_MANIFEST_DIR`:
/// - For Swift: A SwiftPM package folder containing `Package.swift`
/// - For Kotlin: A Gradle project folder containing `build.gradle.kts`
///
/// # Type Declarations
///
/// Use `type Name;` to declare opaque foreign types. These become Rust structs wrapping
/// the native object handle (GlobalRef for JNI, raw pointer for ObjC).
///
/// # Function Declarations
///
/// Functions can be:
/// - **Instance methods**: First argument is `this: &TypeName`
/// - **Static methods**: No `this` argument
///
/// # Supported Types
///
/// - Primitives: `bool`, `i8`-`i64`, `u8`-`u64`, `f32`, `f64`
/// - Strings: `String`, `&str`
/// - Options: `Option<T>` where T is supported
/// - Opaque refs: `&TypeName` for foreign type references
#[proc_macro_attribute]
pub fn ffi(attr: TokenStream, item: TokenStream) -> TokenStream {
    use ffi::{FfiAttribute, FfiBridgeParser};

    let attr = parse_macro_input!(attr as FfiAttribute);
    let item = parse_macro_input!(item as syn::ItemForeignMod);

    match FfiBridgeParser::parse_with_attr(attr, item) {
        Ok(parser) => parser.generate().into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Set by build systems that run rustc in a tree of symlinks, such as a Bazel or Buck2 sandbox.
///
/// Asset paths then resolve without following symlinks and are recorded relative to this directory,
/// so the bundler has to run in it. A relative value is taken against rustc's working directory.
pub(crate) const ASSET_ROOT_ENV: &str = "MANGANIS_ASSET_ROOT";

#[derive(Debug, PartialEq, Eq)]
struct ResolvedAsset {
    source: PathBuf,
    recorded: PathBuf,
}

struct PathResolver {
    src: PathBuf,
    manifest_dir: PathBuf,
    out_dir: Option<PathBuf>,
    file_path: Option<PathBuf>,
    looks_like_rust_analyzer: bool,
    asset_root: Option<PathBuf>,
}

impl PathResolver {
    fn new(src: impl Into<PathBuf>, span: &Span) -> Self {
        let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
        let asset_root = std::env::var_os(ASSET_ROOT_ENV)
            .filter(|root| !root.is_empty())
            .map(PathBuf::from)
            .filter(|root| {
                // Cargo exports the application's environment to downloaded dependencies too.
                !cargo_home(std::env::var_os("CARGO_HOME"), std::env::home_dir)
                    .is_some_and(|home| external_dependency(&manifest_dir, &home, root))
            });
        let manifest_dir = existing_path(&manifest_dir, asset_root.is_none()).unwrap();

        // The output directory is only available when a build script is present
        let out_dir = std::env::var("OUT_DIR")
            .ok()
            .map(|dir| existing_path(Path::new(&dir), asset_root.is_none()).unwrap());

        Self {
            src: src.into(),
            manifest_dir,
            out_dir,
            file_path: span.local_file(),
            looks_like_rust_analyzer: looks_like_rust_analyzer(span),
            asset_root,
        }
    }

    fn resolve_asset(self) -> Result<ResolvedAsset, AssetParseError> {
        let source = self.resolve()?;
        let recorded = match self.asset_root {
            None => source.clone(),
            Some(root) => strip_root(&source, &root)
                .filter(|relative| !relative.as_os_str().is_empty())
                .ok_or_else(|| AssetParseError::OutsideAssetRoot {
                    path: source.clone(),
                    root,
                })?,
        };
        Ok(ResolvedAsset { source, recorded })
    }

    fn resolve(&self) -> Result<PathBuf, AssetParseError> {
        // If this is an absolute path, try to resolve it directly.
        // We only treat absolute paths as absolute if they are canonicalized
        // to a location within the manifest directory or the output directory.
        //
        // Eg. `/path/to/build/dir` is treated as an absolute path if it is within
        // the output directory, but `/src/assets/foo.css` is treated as a relative path
        // because it does not canonicalize to a location within the manifest or output directory.
        if self.src.is_absolute() {
            if let Some(path) = existing_path(&self.src, self.asset_root.is_none())
                .and_then(|path| self.canonicalize_path_within_crate(path).ok())
            {
                return Ok(path);
            }
        }

        // Otherwise, resolve the path relative to the current file or the manifest directory
        let path = if self
            .src
            .as_path()
            .components()
            .next()
            .is_some_and(|component| {
                component == Component::CurDir || component == Component::ParentDir
            }) {
            self.resolve_relative_path()?
        } else {
            self.resolve_manifest_relative_path()
        };

        self.canonicalize_path_within_crate(path)
    }

    /// Resolve paths like `/path/to/file` that are relative to the manifest directory.
    fn resolve_manifest_relative_path(&self) -> PathBuf {
        // Strip the leading slash to make the path relative
        let relative_path = self.src.strip_prefix("/").unwrap_or(self.src.as_path());
        self.manifest_dir.join(relative_path)
    }

    /// Resolve paths like `./path/to/file` or `../path/to/file` that are relative to the current file.
    fn resolve_relative_path(&self) -> Result<PathBuf, AssetParseError> {
        if let Some(parent) = self.file_path.as_ref().and_then(|path| path.parent()) {
            return Ok(parent.join(&self.src));
        }

        // If we are running in rust analyzer, just assume the path is valid and return an error when
        // we compile if it doesn't exist
        if self.looks_like_rust_analyzer {
            let message = concat!(
                "The asset macro was expanded under Rust Analyzer ",
                "which doesn't support paths or local assets yet."
            );

            return Ok(message.into());
        }

        // Otherwise, return an error about the version of rust required for relative assets
        Err(AssetParseError::FileBaseUnavailable)
    }

    /// Make sure a path is within the allowed scope (manifest directory or output directory).
    fn canonicalize_path_within_crate(&self, path: PathBuf) -> Result<PathBuf, AssetParseError> {
        // 1. Convert to absolute path
        let Ok(path) = std::path::absolute(&path) else {
            return Err(AssetParseError::DoesNotExist { path });
        };

        // 2. Ensure the path exists
        let Some(path) = existing_path(&path, self.asset_root.is_none()) else {
            return Err(AssetParseError::DoesNotExist { path });
        };
        // The calling file, manifest and OUT_DIR may use different spellings of a symlinked root.
        let inside = |dir: &PathBuf| {
            if path.starts_with(dir) {
                return path != *dir;
            }
            self.asset_root.as_ref().is_some_and(|root| {
                strip_root(&path, root)
                    .zip(strip_root(dir, root).or_else(|| {
                        (dunce::canonicalize(dir).ok()? == dunce::canonicalize(root).ok()?)
                            .then(PathBuf::new)
                    }))
                    .is_some_and(|(file, base)| file != base && file.starts_with(base))
            })
        };
        if !inside(&self.manifest_dir) && !self.out_dir.as_ref().is_some_and(inside) {
            return Err(AssetParseError::Outside { path });
        }

        Ok(path)
    }
}

// Cargo may spell the root physically and the manifest logically, or vice versa.
// Match the root prefix, keeping the sandbox layout below it (including asset links).
fn strip_root(path: &Path, root: &Path) -> Option<PathBuf> {
    let root = existing_path(root, false)?;
    let relative = path.strip_prefix(&root).ok().or_else(|| {
        let physical = dunce::canonicalize(&root).ok()?;
        path.strip_prefix(&physical).ok().or_else(|| {
            let prefix = path
                .ancestors()
                .skip(1)
                .find(|ancestor| dunce::canonicalize(ancestor).is_ok_and(|dir| dir == physical))?;
            path.strip_prefix(prefix).ok()
        })
    })?;
    Some(relative.to_path_buf())
}

fn cargo_home(
    configured: Option<std::ffi::OsString>,
    home_dir: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    configured
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".cargo")))
}

fn external_dependency(manifest_dir: &Path, cargo_home: &Path, root: &Path) -> bool {
    // Cargo can run rustc from inside the downloaded crate, not the application's root.
    if root.is_absolute() && strip_root(manifest_dir, root).is_some() {
        return false;
    }
    ["registry/src", "git/checkouts"]
        .iter()
        .any(|cache| strip_root(manifest_dir, &cargo_home.join(cache)).is_some())
}

/// The absolute path of an existing file or directory.
///
/// Canonicalizing follows symlinks, which moves a symlinked asset out of the crate, so without
/// `follow_symlinks` the path is normalized lexically instead.
fn existing_path(path: &Path, follow_symlinks: bool) -> Option<PathBuf> {
    if follow_symlinks {
        return dunce::canonicalize(path).ok();
    }

    let mut normalized = PathBuf::new();
    for component in std::path::absolute(path).ok()?.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            component => normalized.push(component),
        }
    }
    normalized.exists().then_some(normalized)
}

/// Parse `T`, while also collecting the tokens it was parsed from.
fn parse_with_tokens<T: Parse>(input: ParseStream) -> syn::Result<(T, proc_macro2::TokenStream)> {
    let begin = input.cursor();
    let t: T = input.parse()?;
    let end = input.cursor();

    let mut cursor = begin;
    let mut tokens = proc_macro2::TokenStream::new();
    while cursor != end {
        let (tt, next) = cursor.token_tree().unwrap();
        tokens.extend(std::iter::once(tt));
        cursor = next;
    }

    Ok((t, tokens))
}

#[derive(Debug, PartialEq, Eq)]
enum AssetParseError {
    FileBaseUnavailable,
    DoesNotExist { path: PathBuf },
    Outside { path: PathBuf },
    OutsideAssetRoot { path: PathBuf, root: PathBuf },
}

impl std::fmt::Display for AssetParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssetParseError::FileBaseUnavailable => {
                write!(f, "Relative paths are only supported in Rust 1.88+.")
            }
            AssetParseError::DoesNotExist { path } => {
                write!(f, "Path {} not found.", path.display())
            }
            AssetParseError::Outside { path } => {
                write!(f, "Path {} is outside of allowed folders.", path.display())
            }
            AssetParseError::OutsideAssetRoot { path, root } => {
                write!(
                    f,
                    "Path {} is outside {ASSET_ROOT_ENV} {}.",
                    path.display(),
                    root.display()
                )
            }
        }
    }
}

/// Rust analyzer doesn't provide a stable way to detect if macros are running under it.
/// This function uses heuristics to determine if we are running under rust analyzer for better error
/// messages.
fn looks_like_rust_analyzer(span: &Span) -> bool {
    // Rust analyzer spans have a struct debug impl compared to rustcs custom debug impl
    // RA Example: SpanData { range: 45..58, anchor: SpanAnchor(EditionedFileId(0, Edition2024), ErasedFileAstId { kind: Fn, index: 0, hash: 9CD8 }), ctx: SyntaxContext(4294967036) }
    // Rustc Example: #0 bytes(70..83)
    let looks_like_rust_analyzer_span = format!("{:?}", span).contains("ctx:");
    // The rust analyzer macro expander runs under RUST_ANALYZER_INTERNALS_DO_NOT_USE
    let looks_like_rust_analyzer_env = std::env::var("RUST_ANALYZER_INTERNALS_DO_NOT_USE").is_ok();
    // The rust analyzer executable is named rust-analyzer-proc-macro-srv
    let looks_like_rust_analyzer_exe = std::env::current_exe().ok().is_some_and(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.contains("rust-analyzer"))
    });
    looks_like_rust_analyzer_span || looks_like_rust_analyzer_env || looks_like_rust_analyzer_exe
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{AssetParseError, PathResolver};
    use tempfile::TempDir;

    struct Ctx {
        crate_root: PathBuf,
        #[expect(unused)]
        out_dir: TempDir,
        out_path: PathBuf,
    }

    impl Ctx {
        fn init() -> Self {
            let out_dir = tempfile::tempdir().unwrap();
            let out_path = dunce::canonicalize(out_dir.path()).unwrap();

            std::fs::write(out_path.join("generated-asset.txt"), b"").unwrap();

            Self {
                crate_root: dunce::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap(),
                out_dir,
                out_path,
            }
        }

        fn create_resolver(&self, src: impl Into<PathBuf>) -> PathResolver {
            PathResolver {
                src: src.into(),
                manifest_dir: self.crate_root.clone(),
                out_dir: Some(self.out_path.clone()),
                file_path: Some(self.crate_root.join("src/lib.rs")),
                looks_like_rust_analyzer: false,
                asset_root: None,
            }
        }
    }

    #[test]
    fn resolve_crate_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("assets/asset.txt").resolve(),
            Ok(ctx.crate_root.join("assets/asset.txt")),
        );

        assert_eq!(
            ctx.create_resolver("/assets/asset.txt").resolve(),
            Ok(ctx.crate_root.join("assets/asset.txt")),
        );
    }

    #[test]
    fn resolve_missing_crate_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("assets/does-not-exist.txt").resolve(),
            Err(AssetParseError::DoesNotExist {
                path: ctx.crate_root.join("assets/does-not-exist.txt"),
            }),
        );

        assert_eq!(
            ctx.create_resolver("/assets/does-not-exist.txt").resolve(),
            Err(AssetParseError::DoesNotExist {
                path: ctx.crate_root.join("assets/does-not-exist.txt"),
            }),
        );
    }

    #[test]
    fn resolve_outside_crate_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("/").resolve(),
            Err(AssetParseError::Outside {
                path: ctx.crate_root,
            }),
        );
    }

    #[test]
    fn resolve_file_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("./asset.txt").resolve(),
            Ok(ctx.crate_root.join("src/asset.txt")),
        );

        assert_eq!(
            ctx.create_resolver("../assets/asset.txt").resolve(),
            Ok(ctx.crate_root.join("assets/asset.txt")),
        );
    }

    #[test]
    fn resolve_missing_file_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("./does-not-exist.txt").resolve(),
            Err(AssetParseError::DoesNotExist {
                path: ctx.crate_root.join("src/does-not-exist.txt"),
            }),
        );

        assert_eq!(
            ctx.create_resolver("../assets/does-not-exist.txt")
                .resolve(),
            Err(AssetParseError::DoesNotExist {
                // The reported path is normalized by `std::path::absolute`, which resolves `..`
                // components on windows but keeps them on unix.
                path: std::path::absolute(ctx.crate_root.join("src/../assets/does-not-exist.txt"))
                    .unwrap(),
            }),
        );
    }

    #[test]
    fn resolve_outside_file_path() {
        let ctx = Ctx::init();

        assert_eq!(
            ctx.create_resolver("./..").resolve(),
            Err(AssetParseError::Outside {
                path: ctx.crate_root.clone(),
            }),
        );

        assert_eq!(
            ctx.create_resolver("..").resolve(),
            Err(AssetParseError::Outside {
                path: ctx.crate_root.clone(),
            }),
        );
    }

    #[test]
    fn resolve_out_path() {
        let ctx = Ctx::init();

        let path = ctx.out_path.join("generated-asset.txt");

        assert_eq!(ctx.create_resolver(&path).resolve(), Ok(path));
    }

    #[test]
    #[cfg(unix)]
    fn resolve_symlinked_out_path() {
        let ctx = Ctx::init();
        let link_root = tempfile::tempdir().unwrap();
        let symlinked_out_path = link_root.path().join("out");
        std::os::unix::fs::symlink(&ctx.out_path, &symlinked_out_path).unwrap();

        let path = symlinked_out_path.join("generated-asset.txt");

        assert_eq!(
            PathResolver {
                src: path,
                manifest_dir: ctx.crate_root.clone(),
                out_dir: Some(ctx.out_path.clone()),
                file_path: Some(ctx.crate_root.join("src/lib.rs")),
                looks_like_rust_analyzer: false,
                asset_root: None,
            }
            .resolve(),
            Ok(ctx.out_path.join("generated-asset.txt")),
        );
    }

    #[test]
    fn resolve_missing_out_path() {
        let ctx = Ctx::init();

        let path = ctx.out_path.join("does-not-exist.txt");

        assert!(matches!(
            ctx.create_resolver(&path).resolve(),
            Err(AssetParseError::DoesNotExist { .. }),
        ));
    }

    #[test]
    fn resolve_outside_out_path() {
        let ctx = Ctx::init();

        assert!(ctx.create_resolver(&ctx.out_path).resolve().is_err());
    }

    /// A crate at `<root>/app` with `assets/real.css`, and `<root>/shared/linked.css` outside it.
    fn asset_root_fixture() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("app/assets")).unwrap();
        std::fs::create_dir_all(root.join("shared")).unwrap();
        std::fs::write(root.join("app/assets/real.css"), b"").unwrap();
        std::fs::write(root.join("shared/linked.css"), b"").unwrap();
        (dir, root)
    }

    fn asset_root_resolver(root: &Path, src: &str, asset_root: Option<PathBuf>) -> PathResolver {
        PathResolver {
            src: src.into(),
            manifest_dir: root.join("app"),
            out_dir: None,
            file_path: Some(root.join("app/src/main.rs")),
            looks_like_rust_analyzer: false,
            asset_root,
        }
    }

    #[test]
    #[cfg(unix)]
    fn asset_root_accepts_a_symlinked_asset_and_records_it_relative_to_the_root() {
        let (_dir, root) = asset_root_fixture();
        std::os::unix::fs::symlink(
            "../../shared/linked.css",
            root.join("app/assets/linked.css"),
        )
        .unwrap();

        assert_eq!(
            asset_root_resolver(&root, "/assets/linked.css", None).resolve(),
            Err(AssetParseError::Outside {
                path: root.join("shared/linked.css"),
            }),
        );
        assert_eq!(
            asset_root_resolver(&root, "/assets/linked.css", Some(root.clone())).resolve_asset(),
            Ok(super::ResolvedAsset {
                source: root.join("app/assets/linked.css"),
                recorded: "app/assets/linked.css".into(),
            }),
        );
    }

    #[test]
    fn asset_root_resolves_file_paths() {
        let (_dir, root) = asset_root_fixture();

        assert_eq!(
            asset_root_resolver(&root, "../assets/real.css", Some(root.clone())).resolve_asset(),
            Ok(super::ResolvedAsset {
                source: root.join("app/assets/real.css"),
                recorded: "app/assets/real.css".into(),
            }),
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_root_keeps_the_asset_link_and_accepts_both_root_spellings() {
        let (_dir, root) = asset_root_fixture();
        let alias_dir = tempfile::tempdir().unwrap();
        let alias = alias_dir.path().join("workspace");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        std::os::unix::fs::symlink(
            "../../shared/linked.css",
            root.join("app/assets/linked.css"),
        )
        .unwrap();

        let mut resolver = asset_root_resolver(&root, "../assets/linked.css", Some(alias.clone()));
        resolver.manifest_dir = alias.join("app");
        let asset = resolver.resolve_asset().unwrap();
        assert_eq!(asset.recorded, Path::new("app/assets/linked.css"));
        assert_eq!(asset.source, root.join("app/assets/linked.css"));

        let logical = asset_root_resolver(&alias, "/assets/linked.css", Some(root))
            .resolve_asset()
            .unwrap();
        assert_eq!(logical.recorded, asset.recorded);
        assert_eq!(logical.source, alias.join("app/assets/linked.css"));
    }

    #[test]
    fn only_downloaded_dependencies_outside_the_root_use_default_paths() {
        let (_dir, root) = asset_root_fixture();
        let app = root.join("app");
        for home in [root.join(".cargo"), root.join("custom-home")] {
            let configured = (home != root.join(".cargo")).then(|| home.clone().into_os_string());
            let detected = super::cargo_home(configured, || Some(root.clone())).unwrap();
            for cache in ["registry/src/index/pkg", "git/checkouts/pkg/rev"] {
                let manifest = home.join(cache);
                std::fs::create_dir_all(&manifest).unwrap();
                assert!(super::external_dependency(&manifest, &detected, &app));
                assert!(super::external_dependency(
                    &manifest,
                    &detected,
                    Path::new(".")
                ));
                assert!(!super::external_dependency(&manifest, &detected, &root));
            }
            assert!(!super::external_dependency(
                &root.join("shared"),
                &detected,
                &app
            ));
        }
    }

    #[test]
    fn generated_assets_must_also_be_below_the_root() {
        let (_dir, root) = asset_root_fixture();
        let mut resolver = asset_root_resolver(&root, "", Some(root.join("app")));
        resolver.out_dir = Some(root.join("shared"));
        resolver.src = root.join("shared/linked.css");
        assert!(matches!(
            resolver.resolve_asset(),
            Err(AssetParseError::OutsideAssetRoot { .. })
        ));
    }

    #[test]
    fn asset_root_rejects_paths_outside_the_crate() {
        let (_dir, root) = asset_root_fixture();

        assert_eq!(
            asset_root_resolver(&root, "/../shared/linked.css", Some(root.clone())).resolve(),
            Err(AssetParseError::Outside {
                path: root.join("shared/linked.css"),
            }),
        );
    }

    #[test]
    fn asset_root_rejects_missing_assets() {
        let (_dir, root) = asset_root_fixture();

        assert!(matches!(
            asset_root_resolver(&root, "/assets/nope.css", Some(root.clone())).resolve(),
            Err(AssetParseError::DoesNotExist { .. }),
        ));
    }

    #[test]
    fn asset_root_rejects_assets_outside_the_root() {
        let (_dir, root) = asset_root_fixture();

        assert_eq!(
            asset_root_resolver(&root, "/assets/real.css", Some(root.join("shared")))
                .resolve_asset(),
            Err(AssetParseError::OutsideAssetRoot {
                path: root.join("app/assets/real.css"),
                root: root.join("shared"),
            }),
        );
    }
}
