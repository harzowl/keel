#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
exec "$root/docs/repo-kit/helpers/shell/format.sh" "$@"
