#!/usr/bin/env bash
# Check both the processor and a full desktop client without terminal features.
set -euo pipefail

check_library() {
    local options=(--locked --package rifflumen --no-default-features "$@")
    cargo tree "${options[@]}" --edges normal --prefix none --format '{p}' |
        awk '/^(crossterm|ratatui|gpui)([ _-]|$)/ {
            print "Unexpected UI dependency: " $0 > "/dev/stderr"
            failed = 1
        }
        END { exit failed }'
    cargo check --lib "${options[@]}"
    cargo test --lib "${options[@]}"
}

check_library
cargo check --locked --lib --no-default-features --features audio-devices,media,sharing
cargo check --locked --lib --no-default-features --features devices,media
check_library --features devices,media,sharing
