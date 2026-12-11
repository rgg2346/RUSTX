#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."

case "${1:-}" in
    "") app_name="Timeline Rust"; executable="timeline-rust" ;;
    --reader) app_name="Timeline Reader"; executable="TimelineReader" ;;
    *) printf 'Usage: %s [--reader]\n' "$0" >&2; exit 2 ;;
esac

export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release --locked --target-dir "$PWD/target" >&2

app_path="$PWD/target/release/bundle/macos/$app_name.app"
mkdir -p "$app_path/Contents/MacOS" "$app_path/Contents/Resources"
install -m 755 target/release/timeline-rust "$app_path/Contents/MacOS/$executable"
plist="$app_path/Contents/Info.plist"
install -m 644 scripts/Info.plist "$plist"
if [[ "$executable" == "TimelineReader" ]]; then
    plutil -replace CFBundleIdentifier -string local.timelinereader.app "$plist"
    plutil -replace CFBundleName -string "$app_name" "$plist"
    plutil -replace CFBundleDisplayName -string "$app_name" "$plist"
    plutil -replace CFBundleExecutable -string "$executable" "$plist"
fi
sips -s format icns icons/icon.png --out "$app_path/Contents/Resources/TimelineRust.icns" >&2

codesign --force --sign - "$app_path"
codesign --verify --strict "$app_path"
printf '%s\n' "$app_path"
