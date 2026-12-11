use std::io::Write;
use std::process::{Command, Stdio};

fn find_js_runtime() -> Option<&'static str> {
    ["node", "bun"].into_iter().find(|&bin| {
        Command::new(bin)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

#[test]
fn large_payloads_encode_without_stack_overflow() {
    let Some(runtime) = find_js_runtime() else {
        // Skip only when neither node nor bun is available in the test environment.
        return;
    };

    let script = r#"
const fs = require("fs");
const vm = require("vm");

const nativeJs = fs.readFileSync(0, "utf8");
const runnable = nativeJs.replace(/export\s*\{[^}]*\}\s*;?/g, "");

let capturedXhrHeader = null;
let capturedFetchHeader = null;

const ctx = {
  RawInterpreter: class {},
  TextEncoder,
  btoa,
  atob,
  Uint8Array,
  Array,
  JSON,
  XMLHttpRequest: class {
    open() {}
    setRequestHeader(k, v) {
      if (k === "dioxus-data") capturedXhrHeader = v;
    }
    send() {
      this.responseText = JSON.stringify({ preventDefault: false, stopPropagation: false });
    }
  },
  fetch: async (_url, opts) => {
    capturedFetchHeader = opts.headers["x-dioxus-data"];
    return {};
  },
  window: { ipc: { postMessage() {} } },
  document: {},
  Node: class {},
  Element: class {},
  HTMLElement: class {},
};

vm.runInNewContext(
  runnable + "\nglobalThis.__test = { handleVirtualdomEventSync, NativeInterpreter };",
  ctx
);

const cases = [
  "",
  "hello",
  "a".repeat(700_000),
  "\u3042".repeat(250_000),
];

for (const value of cases) {
  const payload = JSON.stringify({ value });

  capturedXhrHeader = null;
  ctx.__test.handleVirtualdomEventSync("dioxus://event", payload);
  const decodedXhr = Buffer.from(capturedXhrHeader, "base64").toString("utf8");
  if (decodedXhr !== payload) {
    throw new Error(`handleVirtualdomEventSync mismatch for length ${value.length}`);
  }

  capturedFetchHeader = null;
  const interp = Object.create(ctx.__test.NativeInterpreter.prototype);
  interp.baseUri = "dioxus://index.html";
  interp.fetchAgainstHost("test", { value });
  const decodedFetch = Buffer.from(capturedFetchHeader, "base64").toString("utf8");
  if (decodedFetch !== payload) {
    throw new Error(`fetchAgainstHost mismatch for length ${value.length}`);
  }
}
"#;

    let mut child = Command::new(runtime)
        .args(["-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn JS runtime");

    child
        .stdin
        .take()
        .unwrap()
        .write_all(dioxus_interpreter_js::NATIVE_JS.as_bytes())
        .expect("failed to write NATIVE_JS to stdin");

    let output = child
        .wait_with_output()
        .expect("failed to wait on JS runtime");
    assert!(
        output.status.success(),
        "JS test failed using {runtime}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
