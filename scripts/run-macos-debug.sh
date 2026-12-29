#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# A checkout under ~/Documents is protected by macOS Files and Folders.
# Keep the executable, native libraries and launch directory outside it.
APP_DIR="$HOME/Applications/NIM Rune Debug/im-kit-rune-ui.app"
CONTENTS_DIR="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"
FRAMEWORKS_DIR="$CONTENTS_DIR/Frameworks"
PROFILE="${NIM_BUILD_PROFILE:-dev}"
case "$PROFILE" in
  dev) PROFILE_DIR=debug ;;
  preview) PROFILE_DIR=preview ;;
  *) echo "NIM_BUILD_PROFILE must be dev or preview" >&2; exit 2 ;;
esac
BUILD_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/$PROFILE_DIR"
BINARY="$BUILD_DIR/im-kit-rune-ui"

cargo build --locked --profile "$PROFILE" --manifest-path "$ROOT_DIR/Cargo.toml"

if [[ -e "$APP_DIR" && ! -f "$RESOURCES_DIR/rune-debug-bundle" ]]; then
  echo "Refusing to overwrite an unrelated application at $APP_DIR" >&2
  exit 1
fi
# Match this bundle exactly. Leave other projects and applications alone.
while read -r pid executable; do
  if [[ "$executable" == "$MACOS_DIR/im-kit-rune-ui" ]]; then
    if [[ "${NIM_BUILD_ONLY:-0}" == "1" ]]; then
      echo "The debug app is running. Leaving it unchanged." >&2
      exit 1
    fi
    kill -TERM "$pid" 2>/dev/null || true
  fi
done < <(ps -ax -o pid=,comm=)
rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR" "$FRAMEWORKS_DIR"
touch "$RESOURCES_DIR/rune-debug-bundle"
cp "$ROOT_DIR/assets/icon.icns" "$RESOURCES_DIR/icon.icns"
cp "$BINARY" "$MACOS_DIR/im-kit-rune-ui"
chmod +x "$MACOS_DIR/im-kit-rune-ui"

NIM_LIB_DIR="$(find "$BUILD_DIR/build" -type f -path '*/out/sdk/lib/libnim_bridge.dylib' -print0 \
  | xargs -0 -n1 dirname \
  | while read -r directory; do stat -f '%m %N' "$directory"; done \
  | sort -nr \
  | head -1 \
  | cut -d' ' -f2-)"
if [[ -z "$NIM_LIB_DIR" ]]; then
  echo "Unable to locate the nim native runtime" >&2
  exit 1
fi

for library in libnim_bridge.dylib libnim.dylib libnim_chatroom.dylib libh_available.dylib libnim_quic.dylib libnim_tools_http.dylib; do
  cp "$NIM_LIB_DIR/$library" "$FRAMEWORKS_DIR/$library"
done

install_name_tool -add_rpath '@executable_path/../Frameworks' "$MACOS_DIR/im-kit-rune-ui"

# Apple requires a numeric marketing version. Preserve the full Cargo version
# separately and use the platform's beta suffix for the build number.
VERSION="$(cargo metadata --format-version 1 --no-deps --locked --offline --manifest-path "$ROOT_DIR/Cargo.toml" | /usr/bin/plutil -extract packages.0.version raw -o - -)"
MARKETING_VERSION="${VERSION%%-*}"
BUILD_VERSION="$MARKETING_VERSION"
if [[ "$VERSION" == *-beta ]]; then
  BUILD_VERSION="${MARKETING_VERSION}b1"
fi

cat > "$CONTENTS_DIR/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>NIM IM UIKit</string>
    <key>CFBundleExecutable</key>
    <string>im-kit-rune-ui</string>
    <key>CFBundleIconFile</key>
    <string>icon.icns</string>
    <key>CFBundleIdentifier</key>
    <string>com.netease.nim.im-kit-rune-ui</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>im-kit-rune-ui</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$MARKETING_VERSION</string>
    <key>CFBundleVersion</key>
    <string>$BUILD_VERSION</string>
    <key>NIMUIKitVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>LSMultipleInstancesProhibited</key>
    <false/>
</dict>
</plist>
PLIST

# The debug bundle is local-only. Ad-hoc signing makes it launchable by macOS
# while keeping the generated bundle outside the repository.
codesign --force --deep --sign "${NIM_CODESIGN_IDENTITY:--}" "$APP_DIR" >/dev/null
xattr -cr "$APP_DIR" || true
codesign --verify --deep --strict "$APP_DIR" >/dev/null

if [[ "${NIM_BUILD_ONLY:-0}" == "1" ]]; then
  printf 'Built %s\n' "$APP_DIR"
  exit 0
fi

source "$ROOT_DIR/scripts/native-test-env.sh"

# Avoid activating a different application, probing System Events, or stealing
# focus back from the user after startup. The default launch stays in the background.
launch_flags=(-n)
if [[ "${NIM_FORCE_ACTIVATE:-0}" != "1" ]]; then
  launch_flags+=(-g)
fi
# Pass non-secret launch options explicitly across LaunchServices.
for name in NIM_DATA_DIR NIM_ENABLE_ACCESSIBILITY NIM_AUTO_LOGIN NIM_FORCE_ACTIVATE NIM_LOGIN_MODE NIM_SMS_API_BASE_URL NIM_NATIVE_TEST NIM_TEST_NOS_GATEWAY NIM_TEST_NOS_BUCKET NIM_ROUTE_ENVIRONMENT NIM_REMEMBER_LOGIN NIM_LBS_URLS NIM_LINK_URL NIM_ASYMMETRIC_KEY_A NIM_ASYMMETRIC_KEY_B NIM_ASYMMETRIC_KEY_VERSION NIM_HANDSHAKE_TYPE; do
  if [[ -n "${!name:-}" ]]; then
    launch_flags+=(--env "$name=${!name}")
  fi
done
cd "$HOME"
open "${launch_flags[@]}" -a "$APP_DIR" --args "$@"
printf 'Started %s (accessibility=%s)\n' "$APP_DIR" "${NIM_ENABLE_ACCESSIBILITY:-0}"
