#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

cargo_ver="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
if [[ -z "$cargo_ver" ]]; then
  echo "ERROR: Could not parse version from Cargo.toml" >&2
  exit 1
fi

fail=0
check_contains() {
  local file="$1"
  local expected="$2"
  local label="$3"
  if [[ ! -f "$file" ]]; then
    echo "ERROR: Missing file: $file" >&2
    fail=1
    return
  fi
  if ! grep -Fq "$expected" "$file"; then
    echo "ERROR: $label out of sync in $file (expected '$expected')" >&2
    fail=1
  fi
}

check_contains "package.json" "\"version\": \"$cargo_ver\"" "package.json version"

# Lockfile root versions: a stale root here (package-lock regressed to an
# older release twice) breaks `npm ci` while every manifest looks synced.
if [[ ! -f "package-lock.json" ]]; then
  echo "ERROR: Missing file: package-lock.json" >&2
  fail=1
else
  pkg_lock_ver="$(grep -m1 '"version":' package-lock.json | sed -E 's/.*"version": "([^"]+)".*/\1/')"
  if [[ "$pkg_lock_ver" != "$cargo_ver" ]]; then
    echo "ERROR: package-lock.json root version out of sync (expected '$cargo_ver', found '$pkg_lock_ver')" >&2
    fail=1
  fi
fi
if [[ ! -f "Cargo.lock" ]]; then
  echo "ERROR: Missing file: Cargo.lock (run 'cargo generate-lockfile' or 'cargo check' and commit it)" >&2
  fail=1
else
  cargo_lock_ver="$(awk '/^name = "nufolio-epub-editor"$/{getline; gsub(/"/, "", $3); print $3; exit}' Cargo.lock)"
  if [[ "$cargo_lock_ver" != "$cargo_ver" ]]; then
    echo "ERROR: Cargo.lock root version out of sync (expected '$cargo_ver', found '$cargo_lock_ver')" >&2
    fail=1
  fi
fi
check_contains "README.md" "v$cargo_ver" "README.md version reference"
check_contains "USER_GUIDE.md" "v$cargo_ver" "USER_GUIDE.md version reference"
check_contains "SKILL.md" "$cargo_ver" "SKILL.md version reference"
check_contains "CHANGELOG.md" "## [$cargo_ver]" "CHANGELOG.md release heading"
check_contains "installer/windows/nufolio.iss" "#define AppVersion \"$cargo_ver\"" "Inno Setup fallback AppVersion"
check_contains "installer/linux/io.github.rustednewfie.nufolio-epub-editor.metainfo.xml" "version=\"$cargo_ver\"" "Linux AppStream release version"

for required in \
  "build.rs" \
  "assets/icon.png" \
  "assets/icon.ico" \
  "assets/dmg_background.png" \
  "scripts/build-windows.ps1" \
  "scripts/build-appimage.sh" \
  "installer/linux/io.github.rustednewfie.nufolio-epub-editor.desktop" \
  "installer/linux/io.github.rustednewfie.nufolio-epub-editor.metainfo.xml"; do
  if [[ ! -f "$required" ]]; then
    echo "ERROR: Missing required packaging asset: $required" >&2
    fail=1
  fi
done

if [[ "$fail" -ne 0 ]]; then
  exit 1
fi

echo "OK: version $cargo_ver synced across Cargo.toml, Windows/Linux packaging metadata, and docs."
