#!/usr/bin/env bash
# Builds Tempo-<version>-x86_64.AppImage from an existing release build.
#   cargo build --release
#   packaging/linux/build-appimage.sh
# Set APPIMAGETOOL to the path of appimagetool if it isn't on your PATH.
# The AppImage doesn't bundle graphics or window-system libraries: it uses the
# ones already on the system, like the .deb does. Build on an older Linux
# (such as Ubuntu 22.04) so it runs on newer ones as well.
set -euo pipefail
cd "$(dirname "$0")/../.."

version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
appdir=target/appimage/Tempo.AppDir
tool=${APPIMAGETOOL:-appimagetool}

[ -x target/release/tempo ] || { echo "Run 'cargo build --release' first." >&2; exit 1; }

rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
cp target/release/tempo "$appdir/usr/bin/tempo"
cp packaging/linux/tempo.desktop "$appdir/tempo.desktop"
cp packaging/linux/tempo.desktop "$appdir/usr/share/applications/tempo.desktop"
cp packaging/linux/tempo.png "$appdir/tempo.png"
cp packaging/linux/tempo.png "$appdir/usr/share/icons/hicolor/256x256/apps/tempo.png"
ln -s tempo.png "$appdir/.DirIcon"
cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/tempo" "$@"
RUN
chmod +x "$appdir/AppRun"

out="Tempo-$version-x86_64.AppImage"
ARCH=x86_64 "$tool" --appimage-extract-and-run "$appdir" "target/$out"
chmod +x "target/$out"
echo "Built target/$out"
