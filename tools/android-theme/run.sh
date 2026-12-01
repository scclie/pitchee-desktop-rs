#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "$0")/common.sh"
ref=$(realpath -- "${1:?usage: bash run.sh source-root output-dir [cache-dir]}")
out=$(external_dir "${2:?output-dir required}")
cache=$(external_dir "${3:-${XDG_CACHE_HOME:-$HOME/.cache}/pitchee-android-theme}")
if [[ -n ${JDK:-${JAVA_HOME:-}} ]]; then
    java="${JDK:-$JAVA_HOME}/bin/java"
else
    java=$(command -v java)
fi
java=$(realpath -- "$java")
"$java" -version
bash "$tool/fetch.sh" "$cache"
bash "$tool/extract.sh" "$ref" "$out"
for pair in 'ui-graphics-android-1.12.1:graphics' 'ui-util-android-1.12.1:util' 'material3-android-1.4.0:material3' 'runtime-android-1.12.1:runtime'; do
    unzip -p "$cache/${pair%:*}.aar" classes.jar > "$out/${pair#*:}.jar"
done
(cd -- "$out" && sha256sum --check "$tool/jars.sha256")
runtime="$out/graphics.jar:$out/util.jar:$out/material3.jar:$out/runtime.jar:$cache/collection-jvm-1.4.2.jar:$cache/kotlin-stdlib-2.2.10.jar:$cache/annotations-13.0.jar"
compiler="$cache/kotlin-compiler-embeddable-2.2.10.jar:$cache/kotlin-stdlib-2.2.10.jar:$cache/kotlin-script-runtime-2.2.10.jar:$cache/kotlin-daemon-embeddable-2.2.10.jar:$cache/kotlin-reflect-1.6.10.jar:$cache/kotlinx-coroutines-core-jvm-1.8.0.jar:$cache/annotations-13.0.jar"
"$java" -cp "$compiler" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -jvm-target 11 -classpath "$runtime" -d "$out/oracle.jar" "$out/Oracle.kt"
"$java" -Duser.language=en -Duser.country=US -cp "$out/oracle.jar:$runtime" OracleKt > "$out/fixtures.csv" 2> "$out/luminance.csv"
(cd -- "$repo" && sha256sum --check "$tool/fixture.sha256")
cmp -- "$repo/tests/fixtures/android_theme_roles.csv" "$out/fixtures.csv"
sha256sum -- "$out/fixtures.csv" "$out/Oracle.kt"
