#!/usr/bin/env bash
# Fails when the app version differs between its manifests and CHANGELOG.md.
set -euo pipefail
cd "$(dirname "$0")/.."

# Strip CR: Windows checkouts may convert line endings.
pick() { tr -d '\r' < "$1" | sed -n "$2" | head -n 1; }

crate=$(pick src-tauri/Cargo.toml '/^\[package\]/,/^\[/ s/^name = "\(.*\)"$/\1/p')
declare -A v
v[package.json]=$(pick package.json 's/^  "version": "\(.*\)",$/\1/p')
v[package-lock.json]=$(pick package-lock.json 's/^  "version": "\(.*\)",$/\1/p')
v[package-lock.json:packages[\"\"]]=$(pick package-lock.json '/^    "": {/,/^    }/ s/^      "version": "\(.*\)",$/\1/p')
v[src-tauri/Cargo.toml]=$(pick src-tauri/Cargo.toml '/^\[package\]/,/^\[/ s/^version = "\(.*\)"$/\1/p')
v[src-tauri/Cargo.lock]=$(tr -d '\r' < src-tauri/Cargo.lock | grep -A1 "^name = \"$crate\"$" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1 || true)
v[src-tauri/tauri.conf.json]=$(pick src-tauri/tauri.conf.json 's/^  "version": "\(.*\)",$/\1/p')
v[CHANGELOG.md]=$(pick CHANGELOG.md 's/^## \[\([^]]*\)\].*/\1/p')

want=${v[package.json]}
fail=0
for f in "${!v[@]}"; do
  if [ -z "${v[$f]}" ] || [ "${v[$f]}" != "$want" ]; then
    echo "version mismatch: $f has '${v[$f]}', package.json has '$want'" >&2
    fail=1
  fi
done
[ "$fail" -eq 0 ] && echo "version $want consistent"
exit "$fail"
