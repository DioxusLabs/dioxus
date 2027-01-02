use std::{fs, path::Path, process::Command};

fn custom_html(crate_root: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_dx"))
        .current_dir(crate_root)
        .env("DX_TELEMETRY_ENABLED", "false")
        .args(["config", "custom-html"])
        .args(args)
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
}

#[test]
fn custom_html_requires_force_to_overwrite() {
    let project = tempfile::tempdir().unwrap();
    let crate_root = project.path();
    fs::write(crate_root.join("Cargo.toml"), "").unwrap();
    let index = crate_root.join("index.html");
    let original = "<h1>My custom page</h1>";
    fs::write(&index, original).unwrap();

    custom_html(crate_root, &[]);
    assert!(
        fs::read_to_string(&index).unwrap() == original,
        "existing index.html was modified without --force"
    );

    custom_html(crate_root, &["--force"]);
    assert_eq!(
        fs::read_to_string(&index).unwrap(),
        include_str!("../assets/web/dev.index.html")
    );
}

#[test]
fn custom_html_creates_missing_file() {
    let project = tempfile::tempdir().unwrap();
    let crate_root = project.path();
    fs::write(crate_root.join("Cargo.toml"), "").unwrap();

    custom_html(crate_root, &[]);
    assert_eq!(
        fs::read_to_string(crate_root.join("index.html")).unwrap(),
        include_str!("../assets/web/dev.index.html")
    );
}
