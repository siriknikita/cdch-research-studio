#!/usr/bin/env bash
# Re-pin Ferris in Cargo.lock after changing the tag in Cargo.toml, when the tag exists
# only in a local repository. (With a published tag, `cargo update -p ferris-cdch` is enough.)
#
# Cargo cannot apply source replacement before a lock entry exists, so this script
# resolves once against the local repository's file:// URL and then rewrites the lock
# entry to the declared remote URL. The commit hash is unchanged by the rewrite.
#
# Usage: scripts/update-ferris-lock.sh [PATH_TO_FERRIS_REPO]   (default: ../ferris)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
ferris="$(cd "${1:-$root/../ferris}" && pwd)"
url="$(sed -nE 's/^ferris-cdch = \{ git = "([^"]+)".*/\1/p' "$root/Cargo.toml")"
cd "$root"
config_backup=""
if [[ -f .cargo/config.toml ]]; then config_backup="$(mktemp)"; mv .cargo/config.toml "$config_backup"; fi
cp Cargo.toml Cargo.toml.orig
trap 'mv Cargo.toml.orig Cargo.toml; [[ -n "$config_backup" ]] && mv "$config_backup" .cargo/config.toml || true' EXIT
sed -i.bak "s#git = \"$url\"#git = \"file://$ferris\"#" Cargo.toml && rm -f Cargo.toml.bak
cargo update -p ferris-cdch 2>/dev/null || cargo generate-lockfile
sed -i.bak "s#git+file://$ferris?#git+$url?#" Cargo.lock && rm -f Cargo.lock.bak
grep -A2 'name = "ferris-cdch"' Cargo.lock
echo "Cargo.lock now pins ferris-cdch from $url"
