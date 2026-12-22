#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
profile=${1:-release}
cargo build --locked --profile "$profile"
if [ "$profile" = dev ]; then profile=debug; fi
app="target/$profile/Merry MIDI.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp macos/Info.plist "$app/Contents/"
cp macos/MerryMIDI.icns "$app/Contents/Resources/"
cp assets/GeneralUser-GS-LICENSE.txt "$app/Contents/Resources/"
mkdir -p "$app/Contents/Resources/assets"
for file in assets/*.mid assets/*.midi; do
    if [ -f "$file" ]; then
        cp "$file" "$app/Contents/Resources/assets/"
    fi
done
cp "target/$profile/playmidi" "$app/Contents/MacOS/"
if [ -n "${MACOS_SHORT_VERSION:-}" ] && command -v plutil >/dev/null 2>&1; then
    plutil -replace CFBundleShortVersionString -string "$MACOS_SHORT_VERSION" "$app/Contents/Info.plist"
    plutil -replace CFBundleVersion -string "$MACOS_SHORT_VERSION" "$app/Contents/Info.plist"
fi
if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
    codesign --force --deep --strict --timestamp --options runtime --sign "$MACOS_SIGNING_IDENTITY" "$app"
else
    codesign --force --deep --sign - "$app"
fi
echo "$app"
