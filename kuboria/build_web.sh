#!/usr/bin/env bash
# Builds the browser version into web/dist (index.html + kuboria.wasm).
set -euo pipefail
cd "$(dirname "$0")"
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
cargo build --release --target wasm32-unknown-unknown
mkdir -p web/dist
cp target/wasm32-unknown-unknown/release/kuboria.wasm web/dist/
GLJS=$(ls -d ~/.cargo/registry/src/*/miniquad-0.4.11/js/gl.js | head -1)
python3 - "$GLJS" <<'PY'
import sys
gl = open(sys.argv[1]).read()
tpl = open("web/template.html").read()
open("web/dist/index.html", "w").write(tpl.replace("/*__GL_JS__*/", gl))
PY
echo "Done: web/dist/index.html + web/dist/kuboria.wasm"
echo "Test locally: python3 -m http.server -d web/dist 8080"
