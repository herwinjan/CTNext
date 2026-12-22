#!/bin/zsh
# All checks: Rust (unit tests and clippy), dependency licences, known security problems in the
# dependencies, the Lightroom bridge (Lua) and the Premiere Pro link (JavaScript).
#   ./test.sh
set -euo pipefail
cd "${0:A:h}"
# one layout for all code (app/rustfmt.toml); "cargo fmt --all" puts it right
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
# the edit window checks itself (what it does while you type or switch); it opens for a moment
cargo build --locked
shots=$(mktemp -d)
# (in each language: longer words must fit the panel too)
for lang in en nl de; do CTNEXT_LANG=$lang target/debug/ctnext --inspector-shot "$shots/inspector-$lang" >/dev/null; done
rm -rf "$shots"
python3 -I check_licenses.py
# known security problems in the libraries of Cargo.lock (needs the network for the list)
cargo audit --version >/dev/null 2>&1 || { echo "cargo-audit is missing: cargo install cargo-audit --locked"; exit 1; }
cargo audit
cd ..
# the Premiere Pro link's logic (JavaScript, run with node)
if command -v node >/dev/null; then node app/premiere/test_logic.js; node app/premiere/test_panel.js; else echo "node is missing: the Premiere link's tests did not run"; exit 1; fi
for lua in lua luajit; do
  command -v $lua >/dev/null || continue
  for t in app/lightroom/test_*.lua; do $lua "$t"; done
done
echo "All tests passed"
