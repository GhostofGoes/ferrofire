#!/bin/sh
# Before a CI cache save: leave only dependency build output in <target dir> (ferrofire's own crates, incremental state,
# examples, test/bench binaries and coverage data are rebuilt every run and would only bloat the cache). usage: tools/ci-prune-target.sh <dir>
# sudo because the Linux container builds as root; -depth lets -delete remove non-empty directories.
set -e
d=${1:?usage: ci-prune-target.sh <target dir>}
S=; [ "$(id -u)" = 0 ] || ! command -v sudo >/dev/null || S=sudo
$S find "$d" -depth \( -name '*.profraw' -o -name incremental -o -name examples \
  -o \( \( -path '*/deps/*' -o -path '*/.fingerprint/*' -o -path '*/build/*' \) \
        \( -name 'ferrofire*' -o -name 'libferrofire*' -o -name 'iec61850*' -o -name 'libiec61850*' \) \) \) -delete
# Test/bench/bin executables in deps (no lib prefix, no extension; names are <crate>-<hash>) with their fingerprints, then
# the top-level ferrofire binaries and macOS debug bundles.
$S find "$d" -path '*/deps/*' -type f ! -name 'lib*' ! -name '*.*' -exec sh -c \
  'for f; do rm -rf "$(dirname "$(dirname "$f")")/.fingerprint/$(basename "$f")"; done' sh {} +
$S find "$d" -path '*/deps/*' -type f ! -name 'lib*' ! -name '*.*' -delete
$S find "$d" -depth \( -name '*.dSYM' -o -path "$d/*/ferrofire*" -o -path "$d/*/*/ferrofire*" \) ! -path '*/deps/*' ! -path '*/build/*' ! -path '*/.fingerprint/*' -delete
