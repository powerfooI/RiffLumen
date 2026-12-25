#!/usr/bin/env bash
# Validate both locked workspaces without connecting to audio or MIDI devices.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

python3 -m unittest discover -s desktop -p 'test_*.py'
cargo fmt --all --check
bash tools/check-headless.sh
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo run --locked --release -p rifflumen-lab -- suite builtin "$work/tones"

cd desktop
cargo fmt --all --check
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features --all-targets
cargo test --locked --workspace --all-features --doc
