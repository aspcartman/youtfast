#!/bin/bash
# Build, bundle, sign with a local identity and install into /Applications.
#
#   packaging/install-local.sh
#
# Bundles libmpv like a release candidate (packaging/bundle.py, which needs
# Homebrew's mpv and dylibbundler) but without its native source archive, then re-signs the app with the self-signed
# code-signing identity in the login keychain ($CODESIGN_IDENTITY, by default
# "Spotifast Local", shared with the sibling app), so every build keeps the
# same identity and the Keychain keeps trusting it. Quits a running YouTFast
# before replacing it.
set -euo pipefail
cd "$(dirname "$0")/.."

identity="${CODESIGN_IDENTITY:-Spotifast Local}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
candidate="dist/youtfast-v$version-aarch64-apple-darwin"

cargo build --release -p youtfast
# bundle.py refuses to write over an earlier candidate.
rm -rf "$candidate" "$candidate.zip"
python3 packaging/bundle.py macos --no-native-sources --binary target/release/youtfast >/dev/null
app="$candidate/YouTFast.app"
codesign --force --deep --sign "$identity" "$app"
codesign --verify --deep --strict "$app"

# Quit the running copy, then swap the bundle in place.
osascript -e 'quit app id "io.github.bcosta19.YouTFast"' 2>/dev/null || true
while pgrep -x youtfast >/dev/null; do sleep 0.2; done
rm -rf /Applications/YouTFast.app
ditto "$app" /Applications/YouTFast.app
# Launch Services caches Info.plist's LSEnvironment (the PATH that finds
# yt-dlp and mpv); re-register so Dock and Finder launches see the new one.
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f /Applications/YouTFast.app
echo "Installed YouTFast $version"
