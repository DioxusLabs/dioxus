use std::{
    fs::{self, FileTimes},
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
    time::{Duration, SystemTime},
};

const UNFORMATTED: &str = "fn main() {\n    rsx!{div    {}};\n}\n";
const FORMATTED: &str = "fn main() {\n    rsx!{\n        div {}\n    };\n}\n";
const INVALID_RUST: &str = "fn main( {\n";
const INVALID_RSX: &str = "fn main() {\n    rsx! { % };\n}\n";

fn fixture(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"fmt-check-fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let path = dir.path().join("src/main.rs");
    fs::write(&path, source).unwrap();
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(modified))
        .unwrap();
    dir
}

fn check(dir: &Path, args: &[&str], input: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dx"))
        .current_dir(dir)
        .env("DX_HOME", dir.join(".dx"))
        .env("DX_TELEMETRY_ENABLED", "true")
        .env_remove("TELEMETRY")
        .args(["fmt", "--check"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn assert_exit(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn check_source(source: &str, args: &[&str], expected: i32) {
    let dir = fixture(source);
    let path = dir.path().join("src/main.rs");
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let output = check(dir.path(), args, None);
    assert_exit(&output, expected);
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), modified);
}

#[test]
fn single_file_check() {
    let args = ["--file", "src/main.rs"];
    check_source(UNFORMATTED, &args, 1);
    check_source(FORMATTED, &args, 0);
    check_source(INVALID_RUST, &args, 1);
    check_source(INVALID_RSX, &args, 1);
}

#[test]
fn project_check() {
    check_source(UNFORMATTED, &[], 1);
    check_source(FORMATTED, &[], 0);
}

#[test]
fn project_check_parse_errors() {
    check_source(INVALID_RUST, &[], 1);
    check_source(INVALID_RSX, &[], 1);
}

#[test]
fn all_code_check() {
    check_source("fn main(){}\n", &["--all-code"], 1);
    check_source("fn main() {}\n", &["--all-code"], 0);
    check_source("fn main(){}\n", &["--all-code", "--file", "src/main.rs"], 1);
}

#[test]
fn stdin_check() {
    let dir = fixture(FORMATTED);
    for (input, expected) in [(UNFORMATTED, 1), (FORMATTED, 0), (INVALID_RUST, 1)] {
        let output = check(dir.path(), &["--file", "-"], Some(input));
        assert_exit(&output, expected);
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn raw_check() {
    let dir = fixture(FORMATTED);
    for (input, expected) in [("div    {}", 1), ("\n    div {}\n", 0), ("div {", 1)] {
        let output = check(dir.path(), &["--raw", input], None);
        assert_exit(&output, expected);
        if expected == 0 {
            assert!(output.stdout.is_empty());
        }
    }
}

#[test]
fn package_check_does_not_create_lockfile() {
    let dir = fixture(FORMATTED);
    let output = check(dir.path(), &["--package", "fmt-check-fixture"], None);
    assert_exit(&output, 0);
    assert!(!dir.path().join("Cargo.lock").exists());
}

#[test]
fn check_does_not_write_cli_state() {
    let dir = fixture(FORMATTED);
    let output = check(dir.path(), &[], None);
    assert_exit(&output, 0);
    assert!(!dir.path().join(".dx").exists());
}

#[test]
fn check_rejects_log_file() {
    let dir = fixture(FORMATTED);
    let output = check(dir.path(), &["--log-to-file", "dx.log"], None);
    assert_exit(&output, 2);
    assert!(!dir.path().join("dx.log").exists());

    let output = Command::new(env!("CARGO_BIN_EXE_dx"))
        .current_dir(dir.path())
        .env("DX_HOME", dir.path().join(".dx"))
        .args(["--log-to-file", "dx.log", "fmt", "--check"])
        .output()
        .unwrap();
    assert_exit(&output, 2);
    assert!(!dir.path().join("dx.log").exists());
}
