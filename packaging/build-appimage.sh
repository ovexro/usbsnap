#!/bin/sh
# Build dist/usbsnap-<version>-x86_64.AppImage from the release binary.
# Needs: cargo, curl, sha256sum, and libusb-1.0-0 installed (it is bundled).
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
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib"
install -m 755 target/release/usbsnap "$APPDIR/usr/bin/usbsnap"
cp assets/usbsnap.desktop "$APPDIR/usbsnap.desktop"
cp assets/usbsnap.svg "$APPDIR/usbsnap.svg"

# libusb is the one library the program links to that desktops do not always have.
libusb="$(ldd target/release/usbsnap | awk '/libusb-1.0/ {print $3; exit}')"
[ -f "$libusb" ] || { echo "libusb-1.0 not found; install libusb-1.0-0" >&2; exit 1; }
cp -L "$libusb" "$APPDIR/usr/lib/"

cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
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
