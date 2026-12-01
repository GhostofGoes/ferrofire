#!/bin/sh
# CI: get the ff-rust image without rebuilding it on every job. usage: tools/ci-image.sh <cache file> [save]
# A restored cache file (docker save | zstd) is loaded; otherwise the image is built with `make image`, retried because its
# Dockerfile downloads tools from GitHub release URLs that fail transiently (curl 22, HTTP 618), and with `save` it is written
# to the cache file for the workflow to store.
set -eu
f=${1:?usage: ci-image.sh <cache file> [save]}
if [ -s "$f" ]; then
  zstd -dc "$f" | docker load
  exit 0
fi
n=1
until make image; do
  [ "$n" -lt 3 ] || exit 1
  echo "image build failed (attempt $n); retrying in $((n * 30)) s"
  sleep $((n * 30))
  n=$((n + 1))
done
if [ "${2:-}" = save ]; then
  docker save "${IMAGE:-ff-rust:22.04}" | zstd -T0 -3 -q -o "$f"
fi
