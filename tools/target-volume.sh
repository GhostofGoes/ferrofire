#!/bin/sh
# Name of the Docker volume that holds this worktree's linux build dir: ff-target-<dir name>-<hash of its path><suffix>.
# Stable across runs, different per worktree. Used by the Makefile, build-linux.sh and bench/ieee8500/feeder.sh (one definition).
# usage: tools/target-volume.sh [worktree dir (default: this one)] [suffix, e.g. -amd64]
d=$(cd "${1:-$(dirname "$0")/..}" && pwd -P)
printf 'ff-target-%s-%s%s\n' "$(basename "$d")" "$(printf %s "$d" | shasum | cut -c1-8)" "${2-}"
