#!/bin/bash
# Assemble an unsigned local test bundle beside the selected release binary.
set -eu
binary=${1:-target/release/pulsebar-desktop}
bundle="$(dirname "$binary")/PulseBar.app/Contents"
mkdir -p "$bundle/MacOS"
cp "$binary" "$bundle/MacOS/pulsebar-desktop"
cp apps/desktop/Info.plist "$bundle/Info.plist"
plutil -lint "$bundle/Info.plist"
