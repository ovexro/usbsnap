#!/bin/sh
# Build dist/usbsnap-<version>-x86_64.AppImage from the release binary.
# Needs: cargo, curl, sha256sum. libusb is linked statically into the binary.
# Build on the OLDEST system you want to support (the AppImage needs at least
# the glibc of the machine that built it); the release workflow uses Ubuntu 22.04.
set -eu

cd "$(dirname "$0")/.."
OUT="$PWD/dist"
APPDIR="$OUT/AppDir"
TOOL_VERSION="1.9.1"
TOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
[ -n "$VERSION" ] || { echo "cannot read version from Cargo.toml" >&2; exit 1; }

cargo build --release --locked

mkdir -p "${OUT:?}"
rm -rf "${APPDIR:?}"
mkdir -p "$APPDIR/usr/bin"
install -m 755 target/release/usbsnap "$APPDIR/usr/bin/usbsnap"
cp assets/usbsnap.desktop "$APPDIR/usbsnap.desktop"
cp assets/usbsnap.svg "$APPDIR/usbsnap.svg"

cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/usbsnap" "$@"
RUN
chmod 755 "$APPDIR/AppRun"

TOOL="$OUT/appimagetool-x86_64.AppImage"
if [ ! -x "$TOOL" ]; then
  curl -fsSL -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/$TOOL_VERSION/appimagetool-x86_64.AppImage"
  echo "$TOOL_SHA256  $TOOL" | sha256sum -c -
  chmod 755 "$TOOL"
fi

ARCH=x86_64 "$TOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$OUT/usbsnap-$VERSION-x86_64.AppImage"
echo "built $OUT/usbsnap-$VERSION-x86_64.AppImage"
