#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

version="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
numeric_version="${version%%-*}"
bundle_version="${BUNDLE_VERSION:-${GITHUB_RUN_NUMBER:-$numeric_version}}"
dist_dir="dist"
stage_root="$(mktemp -d "${TMPDIR:-/tmp}/nufolio-dmg.XXXXXX")"
attached_dev=""

mkdir -p "$dist_dir"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin

arm_bin="target/aarch64-apple-darwin/release/nufolio-epub-editor"
intel_bin="target/x86_64-apple-darwin/release/nufolio-epub-editor"

hdiutil_clean() {
  hdiutil "$@"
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
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "assets/icon.png" --out "$iconset_dir/icon_${sz}x${sz}.png" >/dev/null
    dbl=$((sz * 2))
    if [[ "$dbl" -le 512 ]]; then
      sips -z "$dbl" "$dbl" "assets/icon.png" --out "$iconset_dir/icon_${sz}x${sz}@2x.png" >/dev/null
    fi
  done
  cp "assets/icon.png" "$iconset_dir/icon_512x512@2x.png"
  iconutil -c icns "$iconset_dir" -o "$icns_path"
fi

package_dmg() {
  local variant="$1"
  local stage_dir="$stage_root/$variant"
  local app="$stage_dir/Nufolio.app"
  local out_bin="$app/Contents/MacOS/nufolio-epub-editor"
  local rw_dmg="$stage_root/$variant-rw.dmg"
  local dmg="$dist_dir/Nufolio-$version-$variant.dmg"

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
  lipo -archs "$out_bin"
  # Ad-hoc signature only (Developer ID signing/notarization not configured).
  codesign --force --deep --sign - "$app"
  codesign --verify --deep --strict "$app"

  ln -s /Applications "$stage_dir/Applications"
  if [[ -f "assets/dmg_background.png" ]]; then
    mkdir -p "$stage_dir/.background"
    cp "assets/dmg_background.png" "$stage_dir/.background/eink-bg.png"
  fi
  if [[ -f "$icns_path" ]]; then
    cp "$icns_path" "$stage_dir/.VolumeIcon.icns"
  fi

  rm -f "$rw_dmg" "$dmg"
  hdiutil_clean create -volname "Nufolio" -srcfolder "$stage_dir" -ov -format UDRW -fs HFS+ "$rw_dmg" >/dev/null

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
      osascript <<OSA || echo "Note: Finder layout skipped ($variant); E-Ink background bundled in .background/eink-bg.png"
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

  hdiutil_clean convert "$rw_dmg" -format UDZO -imagekey zlib-level=9 -o "$dmg" >/dev/null
  rm -f "$rw_dmg"
  echo "Created $variant DMG: $dmg"
}

package_dmg universal
package_dmg apple-silicon
package_dmg intel
