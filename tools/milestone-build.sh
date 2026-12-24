#!/usr/bin/env bash
# Builds the native executable and the installer of a milestone, for the user to test.
#
#   bash tools/milestone-build.sh M1
#
# It refuses to build anything but a clean, pushed main, runs the local check first, builds the release,
# copies what was built to builds/<milestone>-<commit>/ (not kept in git) and prints the full paths and SHA-256 sums.
# See "Closing a milestone" in docs/process/workflow.md for the steps around it.
set -u
cd "$(dirname "$0")/.." || exit 1
for d in "$HOME/.cargo/bin" "/c/Program Files/nodejs"; do [ -d "$d" ] && PATH="$PATH:$d"; done
MS="${1:-}"
case "$MS" in M[0-9]) ;; *) echo "usage: bash tools/milestone-build.sh M1"; exit 2;; esac

branch=$(git symbolic-ref --short -q HEAD || true)
[ "$branch" = "main" ] || { echo "Not built: the milestone build is made from main, and this is ${branch:-a detached commit}."; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Not built: there are uncommitted or untracked files."; exit 1; }
git fetch -q origin main || { echo "Not built: could not reach the remote to compare main."; exit 1; }
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "Not built: local main and origin/main differ. Pull first."; exit 1; }
if [ ! -f package.json ] || { [ ! -f src-tauri/tauri.conf.json ] && [ ! -f src-tauri/Tauri.toml ]; }; then
  echo "Not built: there is no Tauri project yet (story E1-1 creates it)."; exit 1
fi

bash tools/check.sh || { echo "Not built: the local check fails."; exit 1; }

[ -d node_modules ] || npm ci || { echo "Not built: npm ci failed."; exit 1; }
# Installers of an earlier build must not be handed out as this one.
rm -rf target/release/bundle src-tauri/target/release/bundle
mkdir -p builds; stamp="builds/.build-started"; : > "$stamp"
npm run tauri build || { echo "Not built: the release build failed."; exit 1; }

sha=$(git rev-parse --short HEAD)
out="builds/$MS-$sha"; mkdir -p "$out"
found=0
for dir in target/release src-tauri/target/release; do
  [ -d "$dir" ] || continue
  for f in "$dir"/bundle/nsis/*.exe "$dir"/bundle/msi/*.msi "$dir"/*.exe; do
    [ -f "$f" ] || continue
    [ "$f" -nt "$stamp" ] || continue   # only what this build produced
    cp "$f" "$out/" && found=$((found + 1))
  done
done
rm -f "$stamp"
[ $found -gt 0 ] || { echo "Built, but no executable or installer was found under target/release. Check the bundle settings."; exit 1; }

echo
echo "Milestone $MS, commit $sha. Built files:"
for f in "$out"/*; do
  printf '  %s\n    SHA-256 %s\n' "$(cygpath -w "$(pwd)/$f" 2>/dev/null || echo "$(pwd)/$f")" "$(sha256sum "$f" | cut -d' ' -f1)"
done
