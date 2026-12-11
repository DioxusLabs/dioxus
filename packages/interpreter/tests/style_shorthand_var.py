"""Regression test for #5739: updating a `style` attribute from a literal shorthand
(`background: transparent`) to one using `var()` (`background: var(--accent)`) must
not be reverted by the style restore loop in `setAttributeInner`.

Runs the bundled interpreter JS (src/js/set_attribute.js) in headless Chromium and
checks the computed style. Requires a Chromium/Chrome binary on PATH (or in
$CHROME_BIN).
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUNDLE = HERE.parent / "src" / "js" / "set_attribute.js"

PAGE = """<!doctype html>
<html><head><meta charset="utf-8"></head>
<body>
<div id="parent" style="--accent: crimson;"><span id="target"></span></div>
<pre id="out">not-run</pre>
<script>
window.onerror = function (msg) {{
  document.getElementById("out").textContent = "ERROR " + msg;
}};
</script>
<script>
{bundle}
</script>
<script>
const span = document.getElementById("target");
// Initial mount with a literal shorthand value.
setAttributeInner(span, "style", "display:inline-block;background:transparent", "");
// Update to a shorthand that uses var().
setAttributeInner(span, "style", "display:inline-block;background:var(--accent)", "");
const color = getComputedStyle(span).backgroundColor;
document.getElementById("out").textContent = JSON.stringify({{
  backgroundColor: color,
  inlineStyle: span.getAttribute("style"),
}});
</script>
</body></html>
"""


def find_chromium():
    candidates = [os.environ.get("CHROME_BIN"), "chromium", "chromium-browser", "google-chrome", "chrome"]
    for name in candidates:
        if not name:
            continue
        path = shutil.which(name)
        if path:
            return path
    sys.exit("error: no Chromium/Chrome binary found (set CHROME_BIN)")


def main():
    bundle = BUNDLE.read_text()
    # The bundle is an ES module; inline it as a classic script by dropping the export.
    bundle = re.sub(r"export\s*\{[^}]*\};?\s*$", "", bundle)

    workdir = Path(tempfile.mkdtemp(prefix="style-var-test-", dir="/tmp"))
    try:
        page = workdir / "page.html"
        page.write_text(PAGE.format(bundle=bundle))
        env = dict(os.environ)
        # Chromium's singleton socket path must stay short.
        env["TMPDIR"] = "/tmp"
        proc = subprocess.run(
            [
                find_chromium(),
                "--headless=new",
                "--no-sandbox",
                "--disable-gpu",
                f"--user-data-dir={workdir / 'profile'}",
                "--allow-file-access-from-files",
                "--dump-dom",
                page.as_uri(),
            ],
            capture_output=True,
            text=True,
            timeout=120,
            env=env,
        )
        match = re.search(r'<pre id="out">(.*?)</pre>', proc.stdout, re.S)
        if not match:
            sys.exit(f"error: test page did not run; stderr tail: {proc.stderr[-500:]}")
        out = match.group(1).replace("&quot;", '"').replace("&amp;", "&")
        if out.startswith("ERROR"):
            sys.exit(f"error: {out}")
        result = json.loads(out)
        expected = "rgb(220, 20, 60)"  # crimson
        actual = result["backgroundColor"]
        if actual != expected:
            sys.exit(
                f"AssertionError: background-color after var() update: "
                f"expected {expected}, got {actual} (inline style: {result['inlineStyle']!r})"
            )
        print("ok: background-color follows var(--accent) after a literal-to-var style update")
    finally:
        shutil.rmtree(workdir, ignore_errors=True)


if __name__ == "__main__":
    main()
