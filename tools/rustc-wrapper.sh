#!/bin/bash
# Cargo supplies the compiler as the first argument, followed by rustc flags.
set -eu
compiler=$1
shift

# Cargo has no per-worktree profile setting. Only filter its incremental
# codegen option for linked worktrees, keeping explicit user overrides.
root=${BASH_SOURCE[0]%/*}/..
if [[ -f "$root/.git" && ${CARGO_INCREMENTAL:-} != 1 && "$*" == *incremental=* ]] &&
    git_dir=$(git -C "$root" rev-parse --absolute-git-dir) &&
    [[ -f "$git_dir/commondir" ]]; then
    args=()
    while (( $# )); do
        if [[ $1 == -C && ${2-} == incremental=* ]]; then
            shift 2
        elif [[ $1 == -Cincremental=* ]]; then
            shift
        else
            args+=("$1")
            shift
        fi
    done
    set -- "${args[@]}"
fi

if ! command -v sccache >/dev/null || [[ -z ${HOME:-} ]]; then
    exec "$compiler" "$@"
fi

# All checkouts use one bounded local server. Cargo still owns each target/.
cache="$HOME/.cache/rifflumen"
if [[ ! -d "$cache" ]] && ! mkdir -p "$cache"; then
    exec "$compiler" "$@"
fi
export SCCACHE_DIR="$cache/objects"
export SCCACHE_SERVER_UDS="$cache/server.sock"
export SCCACHE_CACHE_SIZE=2G
export SCCACHE_ALLOW_INCREMENTAL=1
export SCCACHE_IGNORE_SERVER_IO_ERROR=1
exec sccache "$compiler" "$@"
