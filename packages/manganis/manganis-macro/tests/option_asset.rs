use manganis::{Asset, asset, option_asset};

#[test]
fn resolves_existing_asset() {
    const REQUIRED: Asset = asset!("/assets/asset.txt");
    const OPTIONAL: Option<Asset> = option_asset!("/assets/asset.txt");

    let optional = OPTIONAL.expect("option_asset! should return Some for existing assets");
    assert_eq!(optional.to_string(), REQUIRED.to_string());
    assert_eq!(
        REQUIRED.resolve(),
        std::path::absolute(REQUIRED.bundled().absolute_source_path()).unwrap()
    );
}

#[test]
fn missing_asset_returns_none() {
    const OPTIONAL: Option<Asset> = option_asset!("/assets/does_not_exist.txt");

    assert!(OPTIONAL.is_none());
}
