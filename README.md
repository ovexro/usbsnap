# usbsnap

Use your Android phone as a camera for your Linux PC, over a USB cable.

- **New photos arrive on the PC by themselves.** Take a photo on the phone, and a few seconds later it is in `~/Pictures/usbsnap`.
- **A button on the PC takes the photo.** Handy when the phone sits on a stand, a tripod or a copy stand.
- **No cloud, no account, no Wi-Fi.** Just the cable.

![usbsnap importing photos from a phone](docs/screenshots/importing.png)

## Install

On Debian, Ubuntu or Linux Mint (64-bit), one command:

```sh
curl -fsSL https://raw.githubusercontent.com/ovexro/usbsnap/main/install.sh | sh
```

It downloads the latest release, installs it with `apt` (including everything it needs) and sets up USB access for your phone. Then start **usbsnap** from your application menu.

Prefer to do it by hand? Download the `.deb` from the [Releases](https://github.com/ovexro/usbsnap/releases) page and run `sudo apt install ./usbsnap_*_amd64.deb`.

**Other Linux distributions:** download `usbsnap-*-x86_64.AppImage` from the Releases page, make it executable (`chmod +x usbsnap-*.AppImage`) and run it. An AppImage cannot set up USB access by itself, so run this once:

```sh
sudo curl -fsSL https://raw.githubusercontent.com/ovexro/usbsnap/main/assets/70-usbsnap.rules -o /etc/udev/rules.d/70-usbsnap.rules && sudo udevadm control --reload-rules && sudo udevadm trigger
```

(then unplug and replug the phone). If the AppImage will not start because FUSE is missing, run it as `./usbsnap-*.AppImage --appimage-extract-and-run`.

<details>
<summary>Build from source</summary>

You need Rust and the libusb headers (`sudo apt install libusb-1.0-0-dev`):

```sh
cargo build --release      # binary: target/release/usbsnap
cargo install cargo-deb && cargo deb   # optional: build the .deb
```

The udev rule in `assets/70-usbsnap.rules` lets your user access the phone without root.
</details>

## First-time phone setup (about two minutes)

Android keeps USB control switched off until you allow it. You do this once per phone. The app shows the same steps when it cannot find a phone.

1. **Connect the phone with a data cable** (some cables only charge). Pull down the notification shade, tap the USB notification and choose **File transfer**.
2. **Unlock Developer options:** Settings → About phone, then tap the OS / build version **7 times**. You will see "You are now a developer".
3. **Turn on USB debugging:** Settings → (Additional settings →) Developer options → **USB debugging**.
4. **Reconnect the cable.** The phone asks "Allow USB debugging?" (it shows this computer's key). Tick **Always allow from this computer** *before* you tap **Allow**. usbsnap keeps one key for this PC, so you only ever see this prompt once.
5. **Xiaomi, Redmi and Poco only**, for the *Take a photo* button: in Developer options also turn on **USB debugging (Security settings)**. It asks you to sign in with a Mi account. Without it, importing works but the phone refuses remote button presses.

The app should now say *connected, watching for new photos*:

![usbsnap connected, with the list of imported files](docs/screenshots/connected.png)

## Using it

- **Importing is automatic.** Photos and videos from the phone's camera folder (`DCIM/Camera`) are copied to `~/Pictures/usbsnap` while the app is open and the phone is plugged in.
- **The first time you connect a phone, your existing photos are skipped**, so you are not flooded with thousands of files. Want them? Click **Import existing photos…**. Files already copied are never copied twice, and you can press **Stop** at any time and continue later.
- **Take a photo with the phone** wakes the screen, opens the camera app and presses the shutter. The new photo then arrives like any other. Keep the phone unlocked.
- Nothing is ever deleted from the phone. The only phone setting usbsnap changes is the 7-day USB-debugging authorization timeout (turned off, so you are not asked again); you can turn it back on in Developer options.

## Troubleshooting

| What you see | What to do |
|---|---|
| "No phone with USB debugging found" | Check the cable (data, not charge-only), choose *File transfer* on the phone, and repeat the setup steps above. |
| Phone asks "Allow USB debugging?" again | Tick **Always allow from this computer** in the prompt. usbsnap also switches off Android's 7-day authorization timeout on the phone (the *Disable adb authorization timeout* developer option), so you approve the PC once. usbsnap 0.1.0 asked on every connection; update with the install command above. |
| "The phone blocks remote key presses" | Xiaomi/Poco: turn on *USB debugging (Security settings)* (step 5). |
| Permission denied / phone not detected after install | Unplug and replug the phone once (the install sets up a udev rule). |
| Nothing happens after the shutter button | Unlock the phone. Only the phone's stock camera app is supported for now. |

## Good to know

- Tested on a Xiaomi Poco X8 Pro Max. Other Android phones should work for importing; the shutter button depends on how the phone's camera app reacts to the camera key.
- Linux only, 64-bit. The remote shutter uses the stock camera app.
- usbsnap talks to the phone directly (it includes its own ADB implementation); you do not need the `adb` tool. If you also use `adb` yourself and usbsnap cannot reach the phone, run `adb kill-server` first (a running adb server can hold the USB connection).

## License

MIT. See [LICENSE](LICENSE).
