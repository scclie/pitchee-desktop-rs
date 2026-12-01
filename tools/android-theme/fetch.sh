#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "$0")/common.sh"
cache=$(external_dir "${1:-${XDG_CACHE_HOME:-$HOME/.cache}/pitchee-android-theme}")
google=https://dl.google.com/dl/android/maven2
central=https://repo.maven.apache.org/maven2
fetch() {
    local file=$2 hash temporary
    hash=$(awk -v file="$file" '$2 == file { print $1 }' "$tool/artifacts.sha256")
    [[ ${#hash} == 64 ]]
    if [[ -f "$cache/$file" ]] && printf '%s  %s\n' "$hash" "$cache/$file" | sha256sum --check --status; then
        return
    fi
    temporary=$(mktemp "$cache/download.XXXXXXXX")
    if ! curl --fail --location --silent --show-error --proto '=https' --proto-redir '=https' --output "$temporary" "$1/$file"; then
        rm -f -- "$temporary"
        return 1
    fi
    if ! printf '%s  %s\n' "$hash" "$temporary" | sha256sum --check; then
        rm -f -- "$temporary"
        return 1
    fi
    mv -- "$temporary" "$cache/$file"
}
fetch "$google/androidx/compose/compose-bom/2026.09.00" compose-bom-2026.09.00.pom
for artifact in ui-graphics ui-util; do
    fetch "$google/androidx/compose/ui/$artifact-android/1.12.1" "$artifact-android-1.12.1.aar"
done
fetch "$google/androidx/compose/material3/material3-android/1.4.0" material3-android-1.4.0.aar
fetch "$google/androidx/compose/runtime/runtime-android/1.12.1" runtime-android-1.12.1.aar
fetch "$google/androidx/collection/collection-jvm/1.4.2" collection-jvm-1.4.2.jar
for artifact in kotlin-stdlib kotlin-compiler-embeddable kotlin-script-runtime kotlin-daemon-embeddable; do
    fetch "$central/org/jetbrains/kotlin/$artifact/2.2.10" "$artifact-2.2.10.jar"
done
fetch "$central/org/jetbrains/kotlin/kotlin-reflect/1.6.10" kotlin-reflect-1.6.10.jar
fetch "$central/org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/1.8.0" kotlinx-coroutines-core-jvm-1.8.0.jar
fetch "$central/org/jetbrains/annotations/13.0" annotations-13.0.jar
(cd -- "$cache" && sha256sum --check "$tool/artifacts.sha256")
