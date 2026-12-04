#!/usr/bin/env bash
set -euo pipefail
# explicit offline developer tooling, never invoked by cargo tests
source_root=${1:?provide the extracted Core cbee33f53f9730171d191dc377b4db03cec94071 root}
fixtures=$(cd -- "$(dirname -- "$0")" && pwd)
cd -- "$source_root"
sha256sum --check <<'HASHES'
dd27d884cfbd3a6762da6e220f82f9daa765c0c075020c70b0af10713b16ab66  src/json.cpp
912ad51205264de50882c0a1f209ed5858194d225c43f3f9f63f74a5d9187209  src/internal.hpp
a64c89ab9c82263c3afa19fad5a89f584ebbec10033ddd8a31674c69b0ba293f  include/pitchee/pitchee.h
65e20e87f8ccc6a8f88f204b58a5082f1013037f371fc706109e85befca52ee2  include/pitchee/common.h
HASHES
binary=$(mktemp /tmp/opencode/pitchee-serializer-XXXXXX)
trap 'rm -f -- "$binary"' EXIT
"${CXX:-c++}" -std=c++17 -Wall -Wextra -Werror -I src -I include \
  "$fixtures/generate_profiles.cpp" src/json.cpp -o "$binary"
"$binary" "$fixtures"
