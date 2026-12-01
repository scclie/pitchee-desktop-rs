#!/usr/bin/env bash
set -euo pipefail
tool=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
repo=$(cd -- "$tool/../.." && pwd -P)

external_dir() {
    local path
    path=$(realpath -m -- "$1")
    case "$path/" in
        "$repo/"*) echo "cache and output must be outside the repository" >&2; exit 1 ;;
    esac
    mkdir -p -- "$path"
    printf '%s\n' "$path"
}
