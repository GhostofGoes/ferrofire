#!/bin/sh
# Before a CI cache save: leave only dependency build output in <target dir> (ferrofire's own crates, incremental state,
# examples, test/bench binaries and coverage data are rebuilt every run and would only bloat the cache). usage: tools/ci-prune-target.sh <dir>
# sudo because the Linux container builds as root. Matching directories are pruned and removed whole with rm -rf
# (find -delete cannot remove a directory whose contents do not match too).
set -e
d=${1:?usage: ci-prune-target.sh <target dir>}
S=; [ "$(id -u)" = 0 ] || ! command -v sudo >/dev/null || S=sudo
$S find "$d" \( -name '*.profraw' -o -name incremental -o -name examples \
  -o \( \( -path '*/deps/*' -o -path '*/.fingerprint/*' -o -path '*/build/*' \) \
        \( -name 'ferrofire*' -o -name 'libferrofire*' -o -name 'iec61850*' -o -name 'libiec61850*' \) \) \) \
  -prune -exec rm -rf {} +
# Test/bench/bin executables in deps (no lib prefix, no extension; names are <crate>-<hash>) with their fingerprints, then
# the top-level ferrofire binaries and macOS debug bundles.
$S find "$d" -path '*/deps/*' -type f ! -name 'lib*' ! -name '*.*' -exec sh -c \
  'for f; do rm -rf "$(dirname "$(dirname "$f")")/.fingerprint/$(basename "$f")" "$f"; done' sh {} +
$S find "$d" \( -name '*.dSYM' -o -path "$d/*/ferrofire*" -o -path "$d/*/*/ferrofire*" \) ! -path '*/deps/*' ! -path '*/build/*' ! -path '*/.fingerprint/*' \
  -prune -exec rm -rf {} +
