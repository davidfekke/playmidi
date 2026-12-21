# Merry MIDI

Merry MIDI is a desktop MIDI player for Windows, Linux and macOS. Its GPUI window combines a playback timeline with an animated Christmas village. The player reads Standard MIDI files (formats 0 and 1) with midly, synthesizes them with RustySynth and sends PCM audio to the default output device through CPAL. The instruments, artwork and demo are embedded in the executable. Playback works offline without a separate MIDI service or SoundFont installation.

## Play a song

Extract the archive for your platform and run `playmidi.exe` on Windows or `./playmidi` on Linux. On macOS open **Merry MIDI.app**. Press Space to hear the included arrangement of *Deck the Halls*.

The left **Songs** column lists `.mid` and `.midi` files in `assets/`. Click any item to load and play it. On compact windows the same list opens as a drawer from the **Library** button.

Drop a `.mid` or `.midi` file anywhere in the window or use **Open MIDI**. The first matching file starts automatically. An unreadable file leaves the current song loaded. Click or drag the note display to seek. The bars show note activity, and the metadata shows the number of tracks containing notes and the starting tempo. Volume and mute apply only to this app.

The roof and Christmas tree lights respond to note pitch and velocity. Notes rise from the chimney during playback. Click the lower-right corner of the scene to hide or restore the controls.

| Windows and Linux | macOS | Action |
| --- | --- | --- |
| Ctrl+O | ⌘O | Open a file |
| Space | Space | Play or pause |
| S | S | Stop and rewind |
| ← / → | ← / → | Seek five seconds |
| ↑ / ↓ | ↑ / ↓ | Adjust volume by five percentage points |
| M | M | Mute or unmute |
| L | L | Toggle loop |
| V | V | Toggle the expanded visualizer |
| Esc | Esc | Show the controls |
| Ctrl+W / Ctrl+Q | ⌘W / ⌘Q | Close the player |

Linux supports X11 and Wayland. Use a desktop with Vulkan-capable graphics drivers and an ALSA output, which can be provided by PipeWire or PulseAudio. **Open MIDI** uses the desktop's file chooser portal. If it is unavailable, drop a file into the window or pass the path on the command line. On Debian or Ubuntu the main runtime packages are `libasound2` (or `libasound2t64`), `libfontconfig1`, `libfreetype6`, `libxcb1`, `libxkbcommon-x11-0`, `libvulkan1`, and `xdg-desktop-portal` with the appropriate desktop backend.

## Build from source

Install Rust through rustup. The project pins Rust 1.100.1. Keep the files in `assets/` alongside the source when building.

- **Windows** — Use the MSVC Rust toolchain with Visual Studio Build Tools, the Desktop development with C++ workload and a Windows SDK.
- **Linux** — On Debian or Ubuntu, install the build dependencies below.
- **macOS** — Install the Xcode command line tools. GPUI compiles its Metal shaders at runtime.

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libfontconfig1-dev \
    libxkbcommon-x11-dev libwayland-dev libxcb1-dev
```

Use the same Cargo commands on all three platforms.

```sh
cargo run --locked
cargo run --locked -- "path/to/song.mid"
cargo build --release --locked
```

The release binary is in `target/release/`. On macOS, `./macos/bundle.sh` optionally wraps it in a locally signed app bundle. Keep the instrument license with distributed copies.

## Verify

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked --example smoke
```

Unit tests render audio in memory without a device. The last command needs a desktop session and a working audio output. It exercises file drops, muted playback, transport, looping, volume, seeking, visualizer controls and invalid input in a hidden GPUI window.

## Instruments

The bundled [GeneralUser GS 2.0.3](https://github.com/mrbumpy409/GeneralUser-GS) SoundFont is by S. Christian Collins. See the [included license and sample provenance notes](assets/GeneralUser-GS-LICENSE.txt).

## Native builds on GitHub

The **Desktop builds** workflow tests and builds the player on Windows, Linux and macOS for pull requests or manual runs. Pull requests and other non-release runs upload platform artifacts, while manual runs can publish a GitHub release.

To publish an installable release:

1. Open **Actions** in GitHub and select **Desktop builds**.
2. Choose **Run workflow**.
3. Enter a semantic version such as `0.2.0` (the leading `v` is optional).
4. Wait for the Windows, Linux and macOS jobs to finish.

The workflow creates the `v0.2.0` tag and release and attaches a Windows ZIP plus Linux and macOS archives.

### Sign and notarize the macOS app

Apple notarization requires a paid Apple Developer account and a **Developer ID Application** certificate. For manual releases, configure these repository secrets:

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE` | Base64-encoded `.p12` export of the Developer ID Application certificate and private key |
| `MACOS_CERTIFICATE_PASSWORD` | Password used for the `.p12` export |
| `MACOS_SIGNING_IDENTITY` | Full identity such as `Developer ID Application: Example Inc (TEAMID)` |
| `MACOS_NOTARIZATION_KEY` | Base64-encoded App Store Connect API `.p8` key |
| `MACOS_NOTARIZATION_KEY_ID` | App Store Connect API key ID |
| `MACOS_NOTARIZATION_TEAM_ID` | Apple Developer Team ID |

The macOS job imports the certificate into a temporary keychain, signs the app with hardened runtime options, submits it to Apple for notarization, and staples the approval ticket. A notarized release can open normally without a Privacy & Security override. Pull-request builds remain usable but use ad-hoc signing when certificate secrets are not configured.
