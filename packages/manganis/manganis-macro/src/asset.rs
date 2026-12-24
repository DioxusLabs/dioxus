use crate::{
    ASSET_ROOT_ENV, AssetParseError, PathResolver, ResolvedAsset, linker::generate_link_section,
};
use macro_string::MacroString;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use std::hash::{DefaultHasher, Hash, Hasher};
use syn::{
    Token,
    parse::{Parse, ParseStream},
    spanned::Spanned as _,
};

pub struct AssetParser {
    /// The token(s) of the source string, for error reporting
    pub(crate) path_expr: proc_macro2::TokenStream,

    /// The asset itself
    pub(crate) asset: Result<ResolvedAsset, AssetParseError>,

    /// The source of the trailing options
    pub(crate) options: TokenStream2,
}

impl Parse for AssetParser {
    // we can take
    //
    // This gives you the Asset type - it's generic and basically unrefined
    // ```
    // asset!("/assets/myfile.png")
    // ```
    //
    // To narrow the type, use a method call to get the refined type
    // ```
    // asset!(
    //     "/assets/myfile.png",
    //      AssetOptions::image()
    //        .format(ImageFormat::Jpg)
    //        .size(512, 512)
    // )
    // ```
    //
    // But we need to decide the hint first before parsing the options
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // And then parse the options
        let (MacroString(src), path_expr) = input.call(crate::parse_with_tokens)?;
        let asset = PathResolver::new(&src, &path_expr.span()).resolve_asset();
        let _comma = input.parse::<Token![,]>();
        let options = input.parse()?;

        Ok(Self {
            path_expr,
            asset,
            options,
        })
    }
}

impl ToTokens for AssetParser {
    // The manganis macro outputs info to two different places:
    // 1) The crate the macro was invoked in
    //   - It needs the hashed contents of the file, the file path, and the file options
    //   - Most of this is just forwarding the input, the only thing that the macro needs to do is hash the file contents
    // 2) A bundler that supports manganis (currently just dioxus-cli)
    //   - The macro needs to output the recorded path to the asset for the bundler to find later
    //   - It also needs to serialize the bundled asset along with the asset options for the bundler to use later
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self.asset.as_ref() {
            Ok(asset) => tokens.extend(self.expand_asset_tokens(asset)),
            Err(err) => tokens.extend(self.error_tokens(err)),
        }
    }
}

impl AssetParser {
    fn track_asset_root() -> TokenStream2 {
        // Cargo needs the read in the caller's dep-info. Keep it out of const MIR, which
        // rustc serializes into library metadata along with any absolute path literals.
        quote! {
            fn __track_manganis_asset_root() {
                let _ = ::core::option_env!(#ASSET_ROOT_ENV);
            }
        }
    }

    fn expand_asset_tokens(&self, asset: &ResolvedAsset) -> proc_macro2::TokenStream {
        let asset_string = asset.recorded.to_string_lossy();
        let mut asset_str = proc_macro2::Literal::string(&asset_string);
        asset_str.set_span(self.path_expr.span());

        let mut hash = DefaultHasher::new();
        format!("{:?}", self.options.span()).hash(&mut hash);
        format!("{:?}", self.options.to_string()).hash(&mut hash);
        asset_string.hash(&mut hash);
        let asset_hash = format!("{:016x}", hash.finish());

        // Generate the link section for the asset. The link section includes the source path and the
        // output path of the asset. We force the asset to be included in the binary even if it is unused
        // if the asset is unhashed
        let link_section = generate_link_section(quote!(__ASSET), &asset_hash);

        let options = if self.options.is_empty() {
            quote! { manganis::AssetOptions::builder() }
        } else {
            self.options.clone()
        };

        let track_root = Self::track_asset_root();
        quote! {
            {
                #track_root
                // The source is used by the CLI to copy the asset
                const __ASSET_SOURCE_PATH: &'static str = #asset_str;
                // The options give the CLI info about how to process the asset
                // Note: into_asset_options is not a trait, so we cannot accept the options directly
                // in the constructor. Stable rust doesn't have support for constant functions in traits
                const __ASSET_OPTIONS: manganis::AssetOptions = #options.into_asset_options();
                // The input token hash is used to uniquely identify the link section for this asset
                const __ASSET_HASH: &'static str = #asset_hash;
                // Create the asset that the crate will use. This is used both in the return value and
                // added to the linker for the bundler to copy later
                const __ASSET: manganis::BundledAsset = manganis::macro_helpers::create_bundled_asset(__ASSET_SOURCE_PATH, __ASSET_OPTIONS);

                #link_section

                manganis::Asset::new(
                    || unsafe { std::ptr::read_volatile(&__LINK_SECTION) },
                )
            }
        }
    }

    pub(crate) fn expand_option_tokens(&self) -> proc_macro2::TokenStream {
        match self.asset.as_ref() {
            Ok(asset) => {
                let asset_tokens = self.expand_asset_tokens(asset);
                quote! { ::core::option::Option::Some(#asset_tokens) }
            }
            Err(AssetParseError::DoesNotExist { .. }) => {
                let track_root = Self::track_asset_root();
                quote! {{
                    #track_root
                    ::core::option::Option::<manganis::Asset>::None
                }}
            }
            Err(err) => self.error_tokens(err),
        }
    }

    fn error_tokens(&self, err: &AssetParseError) -> proc_macro2::TokenStream {
        let err = err.to_string();
        quote! { compile_error!(#err) }
    }
}
