#!/bin/sh
# usbsnap installer for Debian/Ubuntu/Linux Mint: downloads the latest .deb
# from GitHub Releases and installs it with apt (which pulls in dependencies).
#
#   curl -fsSL https://raw.githubusercontent.com/ovexro/usbsnap/main/install.sh | sh
#
# USBSNAP_DEB=/path/to/usbsnap.deb installs a local file instead (for testing).
set -eu

REPO="ovexro/usbsnap"

say() { printf '%s\n' "$*"; }
die() { printf 'usbsnap install: %s\n' "$*" >&2; exit 1; }

command -v apt-get >/dev/null 2>&1 || die "this installer needs apt (Debian, Ubuntu, Linux Mint). See the README for other systems."
[ "$(uname -m)" = "x86_64" ] || die "only x86_64 packages are built for now (this is $(uname -m))."

if [ "$(id -u)" -eq 0 ]; then SUDO=""; else
  command -v sudo >/dev/null 2>&1 || die "sudo is needed to install packages."
  SUDO="sudo"
fi

tmp="$(mktemp -d)"
[ -n "$tmp" ] && [ -d "$tmp" ] || die "could not create a temporary directory."
trap 'rm -rf "${tmp:?}"' EXIT

if [ -n "${USBSNAP_DEB:-}" ]; then
  [ -f "$USBSNAP_DEB" ] || die "USBSNAP_DEB: no such file: $USBSNAP_DEB"
  cp "$USBSNAP_DEB" "$tmp/usbsnap.deb"
else
  command -v curl >/dev/null 2>&1 || die "curl is needed (sudo apt install curl)."
  say "Looking up the latest usbsnap release..."
  url="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep -o '"browser_download_url": *"[^"]*_amd64\.deb"' \
    | head -n 1 | sed 's/.*"\(https[^"]*\)"/\1/')"
  [ -n "$url" ] || die "could not find a .deb in the latest release."
  say "Downloading $url"
  curl -fsSL -o "$tmp/usbsnap.deb" "$url"
fi

say "Installing (you may be asked for your password)..."
$SUDO apt-get install -y "$tmp/usbsnap.deb"

# Apply the new udev rule to a phone that is already plugged in.
$SUDO udevadm control --reload-rules >/dev/null 2>&1 || true
$SUDO udevadm trigger --subsystem-match=usb >/dev/null 2>&1 || true

say ""
say "Done. Start usbsnap from your application menu (or run: usbsnap)."
say "First time: turn on USB debugging on the phone; the app shows the steps."
