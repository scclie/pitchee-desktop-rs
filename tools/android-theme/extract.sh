#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "$0")/common.sh"
ref=$(realpath -- "${1:?usage: bash extract.sh source-root output-dir}")
out=$(external_dir "${2:?output-dir required}")
(cd -- "$ref" && sha256sum --check "$tool/source.sha256") >&2
theme="$ref/app/src/main/java/io/rovly/pitchee/ui/theme"
{
    cat <<'EOF'
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
EOF
    sed -n '25,99p;116,167p;345,449p' "$theme/PitcheeTheme.kt"
    sed -n '12,96p' "$theme/PitcheeThemes.kt" | grep -v 'labelRes'
    cat "$tool/Main.fragment.kt"
} > "$out/Oracle.kt"
(cd -- "$out" && sha256sum --check "$tool/oracle.sha256") >&2
