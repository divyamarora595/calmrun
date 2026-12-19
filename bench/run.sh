#!/usr/bin/env bash
# Runs real tools through calmrun and keeps one JSON report per run in runs/.
# Usage: bench/run.sh   (needs git, npm, python with tqdm, cargo, pip)
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
bin="$here/target/release/calmrun"
runs="$here/runs"
work="$(mktemp -d)"
cd "$work"
r() { name=$1; shift; echo "== $name"; "$bin" --stats --report "$runs/$name.json" "$@" </dev/null >"$runs/$name.calm.txt" 2>&1; }

r tqdm-train       python "$here/examples/train.py"
r agent-timer      python "$here/examples/agent_timer.py"
r git-clone-tqdm   git clone --progress https://github.com/tqdm/tqdm.git a
r git-clone-ripgrep git clone --progress https://github.com/BurntSushi/ripgrep.git b
mkdir n && cd n && npm init -y >/dev/null
r npm-install      npm install --no-fund --no-audit express typescript eslint
r npm-install-404  npm install this-package-does-not-exist-calmrun-404
cd "$work"
r pip-download     python -m pip download --no-deps --no-cache-dir -d pipdl numpy
cargo new --quiet c && cd c && cargo add --quiet regex serde --features serde/derive
r cargo-build      cargo build
echo "reports in $runs"
