#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

normalize_arch() {
  case "$1" in
    x86_64|amd64) echo "x86_64" ;;
    aarch64|arm64) echo "aarch64" ;;
    *)
      echo "ERROR: Unsupported Linux AppImage architecture '$1' (expected x86_64 or aarch64)." >&2
      exit 1
      ;;
  esac
}

arch_arg=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      if [[ $# -lt 2 ]]; then
        echo "ERROR: --arch requires a value (x86_64 or aarch64)." >&2
        exit 1
      fi
      arch_arg="$2"
      shift 2
      ;;
    -h|--help)
      echo "Usage: $0 [--arch x86_64|aarch64]"
      exit 0
      ;;
    *)
      arch_arg="$1"
      shift
      ;;
  esac
done

host_arch="$(normalize_arch "$(uname -m)")"
target_arch="$(normalize_arch "${arch_arg:-$host_arch}")"

case "$target_arch" in
  x86_64)  rust_target="x86_64-unknown-linux-gnu" ;;
  aarch64) rust_target="aarch64-unknown-linux-gnu" ;;
esac

version="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
if [[ -z "$version" ]]; then
  echo "ERROR: Could not parse version from Cargo.toml" >&2
  exit 1
fi

app_id="io.github.rustednewfie.nufolio-epub-editor"
desktop_src="installer/linux/${app_id}.desktop"
metainfo_src="installer/linux/${app_id}.metainfo.xml"
icon_src="assets/icon.png"

for req in "$desktop_src" "$metainfo_src" "$icon_src"; do
  if [[ ! -f "$req" ]]; then
    echo "ERROR: Missing required Linux packaging asset: $req" >&2
    exit 1
  fi
done

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$desktop_src"
fi

if ! rustup target list --installed | grep -qx "$rust_target"; then
  rustup target add "$rust_target"
fi

lock_flag=()
if [[ -f "Cargo.lock" ]] && [[ "${NUFOLIO_UNLOCKED:-0}" != "1" ]]; then
  lock_flag=(--locked)
fi

echo "Building Nufolio v${version} for ${target_arch} (${rust_target})..."
cargo build --release ${lock_flag[@]+"${lock_flag[@]}"} --target "$rust_target"

bin_path="target/${rust_target}/release/nufolio-epub-editor"
if [[ ! -f "$bin_path" ]]; then
  echo "ERROR: Expected compiled binary at $bin_path" >&2
  exit 1
fi

dist_dir="dist"
stage_root="$(mktemp -d "${TMPDIR:-/tmp}/nufolio-appimage.XXXXXX")"
cleanup() {
  rm -rf "$stage_root"
}
trap cleanup EXIT

mkdir -p "$dist_dir"
appdir="${stage_root}/Nufolio.AppDir"
mkdir -p \
  "${appdir}/usr/bin" \
  "${appdir}/usr/share/applications" \
  "${appdir}/usr/share/metainfo" \
  "${appdir}/usr/share/icons/hicolor/512x512/apps"

cp "$bin_path" "${appdir}/usr/bin/nufolio-epub-editor"
chmod 755 "${appdir}/usr/bin/nufolio-epub-editor"
if command -v strip >/dev/null 2>&1 && [[ "$target_arch" == "$host_arch" ]]; then
  strip --strip-unneeded "${appdir}/usr/bin/nufolio-epub-editor" || true
fi

cp "$desktop_src" "${appdir}/usr/share/applications/${app_id}.desktop"
cp "$desktop_src" "${appdir}/${app_id}.desktop"
cp "$metainfo_src" "${appdir}/usr/share/metainfo/${app_id}.metainfo.xml"
cp "$icon_src" "${appdir}/usr/share/icons/hicolor/512x512/apps/${app_id}.png"
cp "$icon_src" "${appdir}/${app_id}.png"
cp "$icon_src" "${appdir}/.DirIcon"

cat > "${appdir}/AppRun" <<'APPRUN'
#!/bin/sh
set -eu
HERE="$(dirname "$(readlink -f "$0")")"
exec "${HERE}/usr/bin/nufolio-epub-editor" "$@"
APPRUN
chmod 755 "${appdir}/AppRun"

appimagetool_bin="${APPIMAGETOOL:-}"
if [[ -z "$appimagetool_bin" ]]; then
  if command -v appimagetool >/dev/null 2>&1; then
    appimagetool_bin="$(command -v appimagetool)"
  else
    appimagetool_bin="${stage_root}/appimagetool-${host_arch}.AppImage"
    appimagetool_version="${APPIMAGETOOL_VERSION:-1.9.1}"
    tool_url="${APPIMAGETOOL_URL:-https://github.com/AppImage/appimagetool/releases/download/${appimagetool_version}/appimagetool-${host_arch}.AppImage}"
    expected_sha256="${APPIMAGETOOL_SHA256:-}"
    if [[ -z "$expected_sha256" && "$appimagetool_version" == "1.9.1" && -z "${APPIMAGETOOL_URL:-}" ]]; then
      case "$host_arch" in
        x86_64)  expected_sha256="e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03" ;;
        aarch64) expected_sha256="d6a061996de690434996c2a523eafedd0a23780aaf02d69ce364537e71607e94" ;;
      esac
    fi
    if [[ -z "$expected_sha256" ]]; then
      echo "ERROR: No pinned SHA-256 for appimagetool '${appimagetool_version}' (${host_arch}). Set APPIMAGETOOL_SHA256 explicitly." >&2
      exit 1
    fi
    if ! command -v sha256sum >/dev/null 2>&1; then
      echo "ERROR: sha256sum is required to verify downloaded appimagetool." >&2
      exit 1
    fi
    echo "Downloading appimagetool ${appimagetool_version} (${host_arch})..."
    curl -fsSL "$tool_url" -o "$appimagetool_bin"
    printf '%s  %s\n' "$expected_sha256" "$appimagetool_bin" | sha256sum -c -
    chmod 755 "$appimagetool_bin"
  fi
fi

out_appimage="${dist_dir}/Nufolio-${version}-linux-${target_arch}.AppImage"
rm -f "$out_appimage"

# Pass --appimage-extract-and-run when invoking an AppImage tool so containers without FUSE work cleanly.
tool_args=()
if [[ "$appimagetool_bin" == *.AppImage ]]; then
  tool_args=(--appimage-extract-and-run)
fi

ARCH="$target_arch" VERSION="$version" \
  "$appimagetool_bin" ${tool_args[@]+"${tool_args[@]}"} "$appdir" "$out_appimage"
chmod 755 "$out_appimage"

echo "Created Linux AppImage (${target_arch}): ${out_appimage}"
