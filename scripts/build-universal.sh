#!/usr/bin/env bash
set -euo pipefail

# Logging (hybrid, unified across the Nu* companion apps):
#   default    concise progress: version, archs, signing, DMG paths,
#              sizes and SHA-256, plus cargo's per-crate "Compiling"
#              lines streamed live under each architecture heading;
#              other tool chatter (rustup/codesign/hdiutil, incl.
#              hdiutil deprecation warnings) is suppressed and only
#              shown (deprecation lines stripped) on failure.
#   VERBOSE=1  show all tool output exactly as the tools emit it.
VERBOSE="${VERBOSE:-0}"

log() {
  printf '==> %s\n' "$*"
}

# Drop hdiutil/macOS deprecation advisory lines, keep everything else.
filter_deprecations() {
  grep -Eiv 'is deprecated|deprecation warning' "$1" || true
}

# Run a noisy command: silent on success unless VERBOSE=1; on failure,
# replay its captured output (deprecation lines stripped) and fail.
run_quiet() {
  if [[ "$VERBOSE" == "1" ]]; then
    "$@"
    return
  fi
  local log_file status=0
  log_file="$(mktemp "${TMPDIR:-/tmp}/nufolio-build.XXXXXX")"
  "$@" >"$log_file" 2>&1 || status=$?
  if [[ "$status" -ne 0 ]]; then
    filter_deprecations "$log_file" >&2
  fi
  rm -f "$log_file"
  return "$status"
}

# Run a cargo build: stream its per-crate "Compiling" lines live (the
# caller logs the architecture heading first, so each arch's crates are
# grouped under it) and suppress the rest on success. The full output
# is captured; on failure it is replayed (deprecation lines stripped,
# already-shown "Compiling" lines omitted) and the build fails.
# VERBOSE=1 shows cargo output exactly as emitted.
run_cargo_build() {
  if [[ "$VERBOSE" == "1" ]]; then
    "$@"
    return
  fi
  local log_file status=0
  log_file="$(mktemp "${TMPDIR:-/tmp}/nufolio-build.XXXXXX")"
  ( set +o pipefail
    "$@" 2>&1 | awk -v log_file="$log_file" '
      { print >> log_file; fflush(log_file) }
      /^[[:space:]]*Compiling / { print; fflush() }
    '
    exit "${PIPESTATUS[0]}"
  ) || status=$?
  if [[ "$status" -ne 0 ]]; then
    filter_deprecations "$log_file" | grep -Ev '^[[:space:]]*Compiling ' >&2 || true
  fi
  rm -f "$log_file"
  return "$status"
}

file_size_bytes() {
  stat -f%z "$1" 2>/dev/null || stat -c%s "$1"
}

human_size() {
  awk -v bytes="$1" 'BEGIN {
    split("B KiB MiB GiB", units, " ")
    size = bytes; unit = 1
    while (size >= 1024 && unit < 4) { size /= 1024; unit++ }
    if (unit == 1) printf "%d %s", size, units[unit]
    else printf "%.1f %s", size, units[unit]
  }'
}

sha256_of() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    echo "unavailable (no shasum/sha256sum)"
  fi
}

cd "$(dirname "$0")/.."

version="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
numeric_version="${version%%-*}"
bundle_version="${BUNDLE_VERSION:-${GITHUB_RUN_NUMBER:-$numeric_version}}"
dist_dir="dist"
stage_root="$(mktemp -d "${TMPDIR:-/tmp}/nufolio-dmg.XXXXXX")"
attached_dev=""

mkdir -p "$dist_dir"

log "Nufolio $version (bundle $bundle_version) — macOS DMGs: universal (arm64 + x86_64), apple-silicon (arm64), intel (x86_64)"
log "Output directory: $dist_dir/  Signing: ad-hoc (no Developer ID / notarization)  VERBOSE=$VERBOSE"

log "Ensuring Rust targets: aarch64-apple-darwin, x86_64-apple-darwin"
run_quiet rustup target add aarch64-apple-darwin x86_64-apple-darwin
log "Building release binary: aarch64-apple-darwin (arm64)"
run_cargo_build cargo build --release --locked --target aarch64-apple-darwin
log "Building release binary: x86_64-apple-darwin (x86_64)"
run_cargo_build cargo build --release --locked --target x86_64-apple-darwin

arm_bin="target/aarch64-apple-darwin/release/nufolio-epub-editor"
intel_bin="target/x86_64-apple-darwin/release/nufolio-epub-editor"
log "Binaries: $arm_bin, $intel_bin"

# hdiutil with deprecation warnings stripped from stderr (stdout is
# passed through untouched — attach output is parsed by the caller).
# VERBOSE=1 shows hdiutil output exactly as emitted.
hdiutil_clean() {
  if [[ "$VERBOSE" == "1" ]]; then
    hdiutil "$@"
    return
  fi
  local err_file status=0
  err_file="$(mktemp "${TMPDIR:-/tmp}/nufolio-hdiutil.XXXXXX")"
  hdiutil "$@" 2>"$err_file" || status=$?
  filter_deprecations "$err_file" >&2
  rm -f "$err_file"
  return "$status"
}

detach_mounted() {
  local target="$1"
  if [[ -n "$target" ]]; then
    hdiutil_clean detach "$target" >/dev/null 2>&1 || {
      hdiutil_clean detach -force "$target" >/dev/null 2>&1 || true
      diskutil eject "$target" >/dev/null 2>&1 || true
    }
  fi
  if [[ -d "/Volumes/Nufolio" ]] || [[ -d "$target" ]]; then
    hdiutil_clean detach "$target" >/dev/null 2>&1 || hdiutil_clean detach -force "$target" >/dev/null 2>&1 || true
  fi
}

cleanup() {
  if [[ -n "$attached_dev" ]]; then
    detach_mounted "$attached_dev"
    attached_dev=""
  fi
  rm -rf "$stage_root"
}
trap cleanup EXIT

icns_path="$stage_root/icon.icns"
if [[ -f "assets/icon.png" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  iconset_dir="$stage_root/icon.iconset"
  mkdir -p "$iconset_dir"
  log "Generating app icon: assets/icon.png -> icon.icns"
  for sz in 16 32 128 256 512; do
    run_quiet sips -z "$sz" "$sz" "assets/icon.png" --out "$iconset_dir/icon_${sz}x${sz}.png"
    dbl=$((sz * 2))
    if [[ "$dbl" -le 512 ]]; then
      run_quiet sips -z "$dbl" "$dbl" "assets/icon.png" --out "$iconset_dir/icon_${sz}x${sz}@2x.png"
    fi
  done
  cp "assets/icon.png" "$iconset_dir/icon_512x512@2x.png"
  run_quiet iconutil -c icns "$iconset_dir" -o "$icns_path"
fi

package_dmg() {
  local variant="$1"
  local stage_dir="$stage_root/$variant"
  local app="$stage_dir/Nufolio.app"
  local out_bin="$app/Contents/MacOS/nufolio-epub-editor"
  local rw_dmg="$stage_root/$variant-rw.dmg"
  local dmg="$dist_dir/Nufolio-$version-$variant.dmg"

  log "Packaging $variant: $app -> $dmg"

  if [[ -d "/Volumes/Nufolio" ]]; then
    detach_mounted "/Volumes/Nufolio" || true
  fi

  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  if [[ -f "$icns_path" ]]; then
    cp "$icns_path" "$app/Contents/Resources/icon.icns"
  elif [[ -f "assets/icon.png" ]]; then
    cp "assets/icon.png" "$app/Contents/Resources/icon.png"
  fi

  case "$variant" in
    universal)
      lipo -create "$arm_bin" "$intel_bin" -output "$out_bin"
      ;;
    apple-silicon)
      cp "$arm_bin" "$out_bin"
      ;;
    intel)
      cp "$intel_bin" "$out_bin"
      ;;
    *)
      echo "Unknown variant: $variant" >&2
      exit 1
      ;;
  esac

  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>nufolio-epub-editor</string>
  <key>CFBundleIdentifier</key><string>io.github.rustednewfie.nufolio-epub-editor</string>
  <key>CFBundleName</key><string>Nufolio</string>
  <key>CFBundleDisplayName</key><string>Nufolio</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <!-- Declare all 44 UI languages (Language::ALL in src/i18n/mod.rs, same order)
       so macOS system panels and the per-app language setting can match them;
       without this, macOS treats the bundle as English-only. -->
  <key>CFBundleLocalizations</key>
  <array>
    <string>en</string>
    <string>es</string>
    <string>fr</string>
    <string>pt</string>
    <string>de</string>
    <string>tr</string>
    <string>pl</string>
    <string>cs</string>
    <string>sv</string>
    <string>fi</string>
    <string>nb</string>
    <string>da</string>
    <string>sk</string>
    <string>sl</string>
    <string>hr</string>
    <string>it</string>
    <string>nl</string>
    <string>hu</string>
    <string>ro</string>
    <string>lt</string>
    <string>lv</string>
    <string>et</string>
    <string>is</string>
    <string>ca</string>
    <string>eu</string>
    <string>gl</string>
    <string>cy</string>
    <string>ga</string>
    <string>mt</string>
    <string>sq</string>
    <string>vi</string>
    <string>id</string>
    <string>ms</string>
    <string>fil</string>
    <string>sw</string>
    <string>uk</string>
    <string>bg</string>
    <string>sr</string>
    <string>ru</string>
    <string>be</string>
    <string>mk</string>
    <string>el</string>
    <string>hy</string>
    <string>ka</string>
  </array>
  <key>CFBundlePackageType</key><string>APPL</string>
  <!-- Note: CFBundleShortVersionString keeps the semver string (App Store submissions
       require numeric-only X.Y.Z, matching CFBundleVersion above). -->
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$bundle_version</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>EPUB publication</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>org.idpf.epub-container</string>
      </array>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>epub</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
PLIST

  chmod +x "$out_bin"
  local archs
  archs="$(lipo -archs "$out_bin")"
  log "Architectures ($variant): $archs  ($out_bin)"
  # Ad-hoc signature only (Developer ID signing/notarization not configured).
  log "Signing (ad-hoc, no Developer ID): $app"
  run_quiet codesign --force --deep --sign - "$app"
  run_quiet codesign --verify --deep --strict "$app"
  log "Signature verified ($variant): $app"

  ln -s /Applications "$stage_dir/Applications"
  if [[ -f "assets/dmg_background.png" ]]; then
    mkdir -p "$stage_dir/.background"
    cp "assets/dmg_background.png" "$stage_dir/.background/eink-bg.png"
  fi
  if [[ -f "$icns_path" ]]; then
    cp "$icns_path" "$stage_dir/.VolumeIcon.icns"
  fi

  rm -f "$rw_dmg" "$dmg"
  log "Creating read-write DMG ($variant): $rw_dmg"
  run_quiet hdiutil_clean create -volname "Nufolio" -srcfolder "$stage_dir" -ov -format UDRW -fs HFS+ "$rw_dmg"

  local attach_info="" vol_path="" vol_name=""
  attach_info="$(hdiutil_clean attach -readwrite -noverify -noautoopen "$rw_dmg" | grep -E '/Volumes/' | tail -n 1 || true)"
  if [[ -n "$attach_info" ]]; then
    attached_dev="$(echo "$attach_info" | awk '{print $1}')"
    vol_path="$(echo "$attach_info" | sed -E 's/^.*(\/Volumes\/.*)$/\1/')"
  elif [[ -d "/Volumes/Nufolio" ]]; then
    vol_path="/Volumes/Nufolio"
    attached_dev="/Volumes/Nufolio"
  fi

  if [[ -n "$vol_path" ]]; then
    attached_dev="${attached_dev:-$vol_path}"
    vol_name="$(basename "$vol_path")"
    if command -v SetFile >/dev/null 2>&1 && [[ -f "$vol_path/.VolumeIcon.icns" ]]; then
      SetFile -a C "$vol_path" || true
    elif xcrun --find SetFile >/dev/null 2>&1 && [[ -f "$vol_path/.VolumeIcon.icns" ]]; then
      xcrun SetFile -a C "$vol_path" || true
    fi
    if [[ -f "$vol_path/.background/eink-bg.png" ]] && command -v osascript >/dev/null 2>&1; then
      run_quiet osascript <<OSA || echo "Note: Finder layout skipped ($variant); E-Ink background bundled in .background/eink-bg.png"
tell application "Finder"
  tell disk "$vol_name"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 120, 860, 588}
    set viewOptions to the icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 96
    set text size of viewOptions to 13
    set background picture of viewOptions to file ".background:eink-bg.png"
    set position of item "Nufolio.app" of container window to {175, 212}
    set position of item "Applications" of container window to {485, 212}
    close
    open
    update without registering applications
    delay 1
    close
  end tell
end tell
OSA
    fi
    sync
    detach_mounted "${attached_dev:-$vol_path}"
    attached_dev=""
  fi

  log "Converting to compressed DMG ($variant): $dmg"
  run_quiet hdiutil_clean convert "$rw_dmg" -format UDZO -imagekey zlib-level=9 -o "$dmg"
  rm -f "$rw_dmg"
  local dmg_bytes
  dmg_bytes="$(file_size_bytes "$dmg")"
  log "Created $variant DMG: $dmg ($(human_size "$dmg_bytes"), $dmg_bytes bytes)"
  log "SHA-256 ($variant): $(sha256_of "$dmg")  $dmg"
}

package_dmg universal
package_dmg apple-silicon
package_dmg intel

log "Done: 3 DMGs in $dist_dir/ (Nufolio-$version-{universal,apple-silicon,intel}.dmg)"
