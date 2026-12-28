#!/bin/zsh
# Builds CTnext.app and puts it in /Applications.
#   ./bundle.sh            build, sign, install and start
#   ./bundle.sh --no-start do not start it
#   ./bundle.sh --dmg      make dist/CTnext-<version>.dmg for other people's Macs;
#                          installs nothing and leaves the running CTnext alone
#   ./bundle.sh --dmg-intel the same for Macs with an Intel processor:
#                          dist/CTnext-<version>-intel.dmg (needs rustup with the target
#                          x86_64-apple-darwin; the Rust of Homebrew builds for this Mac only)
# Signed with your Apple Development certificate, so the macOS permission
# (Accessibility) stays valid after a new version.
# The disk image is never signed with that certificate (it carries your name): it is
# signed with the certificate named in CTNEXT_SIGN, else the self-made one named
# "CTnext" in the login keychain, or else ad hoc. Either way macOS
# warns on another Mac at the first start (README.md says what to do then).
set -euo pipefail
cd "${0:A:h}"

APP_NAME="CTnext"
BUNDLE_ID="app.ctnext"
DEST="/Applications"
[[ -w "$DEST" ]] || DEST="$HOME/Applications"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BUILD=$(git rev-list --count HEAD 2>/dev/null || echo 1)
MODE="${1:-}"
# for Intel Macs: the same disk image, built for the other processor
CROSS=""
SUFFIX=""
if [[ "$MODE" == "--dmg-intel" ]]; then
  MODE="--dmg"
  CROSS="x86_64-apple-darwin"
  SUFFIX="-intel"
fi
if [[ "$MODE" == "--dmg" ]]; then
  # the self-made certificate "CTnext" of the login keychain, when there is one: with it
  # macOS sees every version as the same app, so the Accessibility permission stays
  IDENTITY="${CTNEXT_SIGN:-}"
  if [[ -z "$IDENTITY" ]] && security find-identity -p codesigning | grep -q '"CTnext"'; then IDENTITY="CTnext"; fi
else
  IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development:.*\)"/\1/p' | head -1)
fi

# the exact library versions of Cargo.lock (CTnext and the plug-ins that come with it)
TARGET="target/release"
if [[ "$MODE" == "--dmg" ]]; then
  # a program keeps the folders it was built in (in its error texts), and those hold your
  # user name: for other people's Macs they are replaced. Built in a folder of its own,
  # so the everyday build is not redone each time.
  TARGET="target/public/release"
  CARGO=(cargo)
  if [[ -n "$CROSS" ]]; then
    TARGET="target/public/$CROSS/release"
    # the Rust that can build for the other processor, in the version of the everyday one
    RUSTUP="${RUSTUP:-/opt/homebrew/opt/rustup/bin/rustup}"
    TOOLCHAIN=$(rustc --version | awk '{print $2}')
    if ! "$RUSTUP" target list --toolchain "$TOOLCHAIN" --installed 2>/dev/null | grep -q -x "$CROSS"; then
      echo "Rust $TOOLCHAIN for $CROSS is missing: rustup toolchain install $TOOLCHAIN --profile minimal --target $CROSS"
      exit 1
    fi
    # (its folder in front: cargo takes the first rustc it finds)
    PATH="$("$RUSTUP" run "$TOOLCHAIN" rustc --print sysroot)/bin:$PATH"
    # building for the other processor, Rust's own tool for leaving out the debug notes
    # does not start (its library is not where it looks): done below with the system's
    export CARGO_PROFILE_RELEASE_STRIP=false
  fi
  CARGO_TARGET_DIR=target/public RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$HOME/.rustup=/rustup --remap-path-prefix=$PWD=/ctnext --remap-path-prefix=$HOME=/home" \
    "${CARGO[@]}" build --release --locked --workspace ${CROSS:+--target=$CROSS}
  if [[ -n "$CROSS" ]]; then
    for program in "$TARGET"/ctnext "$TARGET"/*(.x); do strip -S "$program"; done
  fi
  # nothing of the home folder may be left in what goes out
  for program in "$TARGET"/ctnext "$TARGET"/*(.x); do
    if strings -a "$program" | grep -q -F "$HOME"; then
      echo "$program still names your home folder: not packaged."
      exit 1
    fi
  done
else
  cargo build --release --locked --workspace
fi
# what earlier versions left in the build folder goes (it only grows otherwise)
./tidy.sh || true

WORK=$(mktemp -d)
APP="$WORK/$APP_NAME.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp $TARGET/ctnext "$APP/Contents/MacOS/ctnext"

# the plug-ins that come with CTnext: plugin.json and the program, each in its folder
for dir in plugins/*/; do
  id=${${dir%/}:t}
  program=$(sed -n 's/^ *"program": *"\([^"]*\)".*/\1/p' "$dir/plugin.json" | head -1)
  mkdir -p "$APP/Contents/Resources/plugins/$id"
  cp "$dir/plugin.json" "$APP/Contents/Resources/plugins/$id/"
  cp "$TARGET/$program" "$APP/Contents/Resources/plugins/$id/$program"
done

# app icon
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
$TARGET/ctnext --write-app-icon "$WORK/icon.png"
for s in 16 32 128 256 512; do
  sips -z $s $s "$WORK/icon.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$WORK/icon.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleExecutable</key><string>ctnext</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$BUILD</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSAppleEventsUsageDescription</key><string>CTnext regelt het volume en bedient apps zoals Lightroom en Raycast.</string>
</dict>
</plist>
PLIST

# the plug-in programs first (code inside the app is signed before the app itself)
SIGN_AS="${IDENTITY:--}"
[[ -n "$IDENTITY" ]] || echo "No certificate to sign with: signed ad hoc (the permission may be lost after each version)."
for program in "$APP"/Contents/Resources/plugins/*/*(.); do
  [[ "${program:t}" == plugin.json ]] && continue
  codesign --force --timestamp=none --sign "$SIGN_AS" --identifier "$BUNDLE_ID.plugin.${program:h:t}" "$program"
done
codesign --force --timestamp=none --sign "$SIGN_AS" --identifier "$BUNDLE_ID" "$APP"
codesign --verify --strict "$APP"

if [[ "$MODE" == "--dmg" ]]; then
  # a window with the app, a shortcut to Applications to drag it to, and what to do
  # about the warning macOS gives
  STAGE="$WORK/dmg"
  mkdir -p "$STAGE" dist
  ditto "$APP" "$STAGE/$APP_NAME.app"
  ln -s /Applications "$STAGE/Applications"
  cp ../release/FIRST-START.txt "$STAGE/Read me first.txt"
  DMG="dist/$APP_NAME-$VERSION$SUFFIX.dmg"
  rm -f "$DMG"
  hdiutil create -quiet -volname "$APP_NAME $VERSION${SUFFIX:+ Intel}" -srcfolder "$STAGE" -fs HFS+ -format UDZO "$DMG"
  hdiutil verify -quiet "$DMG"
  rm -rf "$WORK"
  echo "Made: app/$DMG ($VERSION, build $BUILD, signed as ${IDENTITY:-ad hoc})"
  shasum -a 256 "$DMG"
  exit 0
fi

# copy next to the old one first; only when that worked, swap them (the old one
# comes back if the swap fails), so a failed copy never leaves you without CTnext
NEW="$DEST/.$APP_NAME-nieuw.app"
OLD="$DEST/.$APP_NAME-oud.app"
rm -rf "$NEW" "$OLD"
ditto "$APP" "$NEW"
codesign --verify --strict "$NEW"
pkill -x ctnext 2>/dev/null || true
sleep 1
if [[ -e "$DEST/$APP_NAME.app" ]]; then mv "$DEST/$APP_NAME.app" "$OLD"; fi
if mv "$NEW" "$DEST/$APP_NAME.app"; then
  rm -rf "$OLD"
else
  echo "Installing failed; the previous version is put back."
  [[ -e "$OLD" ]] && mv "$OLD" "$DEST/$APP_NAME.app"
  exit 1
fi
rm -rf "$WORK"
echo "Installed: $DEST/$APP_NAME.app ($VERSION, build $BUILD)"

if [[ "$MODE" != "--no-start" ]]; then
  open "$DEST/$APP_NAME.app"
fi
