<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/drezimo-logo-dark.svg">
    <img src="assets/logo/drezimo-logo-light.svg" alt="Drezimo Soundboard" width="320">
  </picture>
</h1>

A physical soundboard for [Voicemod](https://www.voicemod.net/): 36 pads, 6 function keys, a rotary encoder and a small OLED display, connected to the PC with a single USB cable.

**Status:** the first unit is built and works: the PCB (v0.2) with its keys, LEDs, display and knob, closed in its 3D-printed enclosure. The desktop app runs on Windows and macOS (Apple Silicon), comes with an installer for each and keeps itself and the board's firmware up to date.

## Hardware

- RP2040-Zero (RP2040, USB-C)
- 6×6 sound pads + 6 function keys, MX switches soldered to the PCB, 7×6 diode matrix
- 42 SK6812MINI-E reverse-mount RGB LEDs, one per key
- 1.3" SH1106 OLED (I²C) and an EC11 encoder with push button
- Custom 2-layer PCB
- 3D-printed enclosure in two parts, a top shell and a bottom, closed by six M3 screws from below
- Powered from USB only

<p align="center">
  <img src="hardware/pcba-bottom.png" alt="The bottom of the PCB v0.2: the 42 LEDs with their diodes and capacitors, the RP2040-Zero's place and the Drezimo logo" width="400">
  <br>
  <sub>The bottom of the PCB v0.2 as the fab assembles it: the LEDs and the small parts. The switches, the RP2040-Zero, the LED buffer, the knob and the display are soldered by hand.</sub>
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/images/case-shell.webp" alt="The enclosure's top shell: a matte black tray with 42 key openings, the display's window and the knob's hole, the Drezimo logo and the six function keys' labels in white"></td>
    <td width="50%"><img src="docs/images/case-bottom.webp" alt="The enclosure's bottom seen from inside: a plate with a grid of ribs, six standoffs for the screws and four closed pockets"></td>
  </tr>
  <tr>
    <td align="center"><sub>The top shell: the logo and the function keys' labels are printed flush in white</sub></td>
    <td align="center"><sub>The bottom, from inside: six standoffs for the screws, ribs and posts under the keys, keyholes for an optional stand</sub></td>
  </tr>
</table>

## The app

<p align="center">
  <img src="docs/images/app-soundboard.webp" alt="The Drezimo app: the board's current page as 6×6 pads with Voicemod's pictures and LED colours, two macro pads among them, the display's live picture and the knob at the top right" width="720">
</p>

- **Soundboard:** the board's current page in the window, with Voicemod's pictures and the LEDs' live colours, playable from there too, and the display's live picture. Voicemod's soundboards and voices come as pages of 36 pads; a sound outside the Voicemod licence blinks red with "PRO ONLY" when pressed.
- **Your own pages:** sounds, voices and actions (stop the sounds, mute the microphone, the voice changer, a random voice, hear myself, mute for me, background effects, go to a page, the overlay, the volumes back) in the order you want, with your own names, LED colours and sound volumes, before Voicemod's soundboards on the board; every change can be undone with Ctrl+Z.
- **Macros:** one pad playing sounds on tracks along a time line, one after the other or over each other, cut where you want and with their own volume, with voices and switches at their times; How it works walks through the editor with a time line to try.
- **Your own sounds:** the Sounds page records what the computer plays (a video, a game, a call), your microphone or both, up to five minutes, each source from the device you pick and at its own level. Cut out the part you want with the two handles, listen to it (only you hear it) and save: a short fade takes the click out of the cut, and an even volume brings it to the level of your other sounds. It goes into your own soundboard in Voicemod, free or PRO, and onto a pad or into a macro in a click; cut again or renamed, it takes the old copy's place on its pads. Import a file instead, or drop one on the page: MP3, WAV, OGG, FLAC, M4A or a video's sound. Trim the silence finds where the sound is heard, Save as a new sound keeps the first, and each sound can have a colour, which the pads you put it on take, and a picture. The recorder can also take your voice as Voicemod changes it.
- **Instant replay:** turned on, it keeps the last 15 seconds to 5 minutes of the computer, the microphone or both (in Sounds › Quick recording, the same choice as a pad held to record), in memory only. A keyboard shortcut of up to three keys (Ctrl+Alt+F9 at first) saves them from any program, games included, as do a pad, a knob gesture, the action wheel and the tray icon: the replay becomes a sound trimmed to where it's heard, ready to cut or straight in Voicemod, and a notice on the screen says so.
- **Record on a pad:** on your own pages, hold an empty pad, on the board or in the window, while something plays: it records what the computer plays, or your microphone, or both, as picked once for it and the instant replay in Sounds › Quick recording, and blinks red while the display and the screen count the time, and when you let go the sound is saved, sent to Voicemod and put on that pad. A tap does nothing.
- **Packs of sounds:** export the sounds you pick as a `.drezimo-sounds` file, with their recordings, cuts, colours and pictures, and import a friend's: the sounds already there are left out.
- **PC overlay:** the page's sounds on top of the other windows when the page changes or the knob is held, on the screen and in the corner you choose.
- **The computer too:** a pad, a knob gesture, a slice of the action wheel or a macro step can press a keyboard shortcut in the program in front (held down while the pad is, for a push-to-talk) or a media key, open a program or a link, type a ready message where the cursor is, play a random sound from a soundboard, a page or a list, or spin the roulette: a light runs over the page, slows down and plays the pad it stops on.
- **Action wheel:** a long press of the knob (or another gesture of your choice) opens a wheel of your shortcuts on the screen, pages, actions or macros around the Drezimo logo, and turning the knob picks one.
- **Drezimo Wrapped:** on the 1st of each month, the month just ended: how many sounds, the top five, the days and hours, and a heat map of the pads that lights up on Drezimo itself, plus 63 trophies (ten of them for the game room) to win over the years. Counted on this computer only, never sent anywhere, and carried by the backup; Settings stops it opening by itself and opens past months.
- **Game room:** five games on Drezimo's pads, knob and display (Moles, Simon, Memory, Reflex and Snake), with records and trophies; their sounds play on the computer only, never into the microphone.
- **Updates:** the app updates itself and the board's firmware, and says what is new.
- **Support:** a report to copy, without personal paths, and a hardware test for a board just built.
- In English and Italian.

<p align="center">
  <img src="docs/images/app-macros.webp" alt="The Macro editor: a macro's sounds as blocks on three tracks along the seconds, the music's block selected with its volume line rising and falling, the actions on a row of their own, and below the box of the selected sound with its volume shapes" width="720">
  <br>
  <sub>The Macro editor: sounds on tracks along a time line, the music fading in and out under the others, voices and switches at their times</sub>
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/images/app-sounds-editor.webp" alt="The Sounds page cutting a recording: the whole 16-second recording as a wave, the part between the two yellow handles, from 3.4 s to 12.6 s, in amber, with Listen, the zoom, the name, Fade at the edges, Even volume and Send to Voicemod"></td>
    <td width="50%"><img src="docs/images/app-sounds-list.webp" alt="The Sounds page: five recorded sounds with their length, day and wave, each In Voicemod with a Put on a pad button"></td>
  </tr>
  <tr>
    <td align="center"><sub>A recording cut with the two handles</sub></td>
    <td align="center"><sub>Your sounds, in Voicemod and ready for a pad</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="56%"><img src="docs/images/app-pages.webp" alt="The page editor: a custom page of sounds, voices, actions and macros, a pad selected with its name, volume, mode in Voicemod and LED colour below"></td>
    <td width="44%"><img src="docs/images/action-wheel.webp" alt="The action wheel on the screen: eight slices of pages, actions and macros around the Drezimo logo, the one turned to lit in amber"></td>
  </tr>
  <tr>
    <td align="center"><sub>The page editor</sub></td>
    <td align="center"><sub>The action wheel, picked by turning the knob</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/overlay.webp" alt="The PC overlay: the page's 36 pads with their names and LED colours" width="560">
  <br>
  <sub>The PC overlay</sub>
</p>

## Installing the app

Download the Windows installer (`-setup.exe`) from [Releases](https://github.com/ontech7/drezimo-soundboard/releases). It needs Voicemod, free or PRO, on the same PC. The app then starts with Windows, in the notification area, and keeps itself and the board's firmware up to date. The installer is not code-signed: at the first install Windows asks to confirm an unknown publisher (More info → Run anyway).

On a Mac with Apple Silicon, download the disk image (`.dmg`), open it and drag Drezimo Soundboard to Applications. It also needs Voicemod, and keeps itself and the board's firmware up to date; starting with macOS is a switch in its Settings. The app is not signed by Apple: the first time, macOS refuses to open it, then System Settings → Privacy & Security → Open Anyway lets it start (or run `xattr -cr "/Applications/Drezimo Soundboard.app"`).

## How it works

The board talks to a desktop bridge app over USB. The app controls Voicemod through its Control API and reads Voicemod's log to know which sounds are actually playing, so the LEDs and the display match Voicemod's own soundboard. The app draws the display's pictures and the board shows them, so the texts are translated in the app.

The Sounds page records the computer's audio from its output device (WASAPI loopback on Windows, a Core Audio process tap on macOS 14.6 and later) and the microphone with `cpal`, mixed at 48 kHz. A sound keeps its whole recording, so it can be cut again, and goes to Voicemod through the bridge its own window uses for a dropped file; saved while Voicemod is closed, it goes once Voicemod opens. On a Mac, the first recording asks for permission to use the microphone or to record the computer's audio. The instant replay keeps each source's last seconds in memory as 16-bit samples at the device's own rate, about 58 MB for five minutes of stereo at 48 kHz, and fills the gaps a quiet loopback leaves by the device's own clock; its shortcut is a system-wide hotkey, registered only while the replay is on. Imported files are decoded with `symphonia` (WEBM videos only with Vorbis sound: Opus is not supported yet). A pack is a zip file of WAV and PNG files with a `pack.json` of names, cuts and colours.

## Repository layout

| Path | Contents |
|---|---|
| `hardware/scripts/` | Python scripts that generate the KiCad schematic and PCB, check the design and export review documents and fab files |
| `hardware/pcb/` | KiCad 10 project, generated by the scripts |
| `firmware/` | RP2040-Zero firmware (Arduino core for RP2040, built with `arduino-cli`) |
| `app/` | Bridge app for macOS and Windows (Tauri 2: Rust core, React settings window) |
| `site/` | Landing page with the board in 3D (three.js, Vite) and the latest installer; a Dockerfile serves it with nginx |
| `hardware/lib/` | Project symbol and footprints (RP2040-Zero, MX switch, logo silkscreen) |
| `hardware/enclosure/` | The 3D-printed enclosure, generated from the PCB file and caliper readings (Python, build123d): the generator, its tests and the print files |
| `assets/logo/` | Logo (SVG) and app icon |
| `simulator/dummy-board.html` | 1:1 browser simulator of the board; can connect to Voicemod |
| `tools/` | Voicemod API probe, log watcher and behaviour experiments |
| `docs/` | Design notes and decisions (`project.md`), screenshots |

## Building the hardware files

Requires KiCad 10. On macOS:

```sh
cd hardware/scripts
python3 build_schematic.py
python3 check_design.py
/Applications/KiCad/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 build_pcb.py
python3 export_docs.py   # schematic PDF, 1:1 fit-check PDFs, 3D renders, DRC report in hardware/docs/
/Applications/KiCad/KiCad.app/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 export_fab.py
```

`build_pcb.py` and `export_fab.py` need KiCad's bundled Python, which provides the `pcbnew` module. Edit the scripts, not the generated KiCad files.

`export_fab.py` writes the JLCPCB package to `hardware/fab/`: the Gerber + drill zip, the assembly BOM with LCSC part numbers and the placement file (CPL). All assembled parts are on the bottom side; the SK6812MINI-E is a JLCPCB "Standard PCBA only" part. The switches, the RP2040-Zero, the SN74AHCT125N, the OLED module and the encoder are hand-soldered.

## Building the enclosure files

Requires [`uv`](https://docs.astral.sh/uv/), which installs Python and build123d on the first run.

```sh
cd hardware/enclosure
uv run python -m drezimo_case shell    # the top shell
uv run python -m drezimo_case bottom   # the bottom
uv run pytest -q
```

Each command writes the part to `hardware/enclosure/print/` as STEP and 3MF, lying as it is printed, with a picture of it cut through. With `--bambu` after the name, and Bambu Studio installed (macOS), it also writes a Bambu Studio project for the P1S with the print settings decided, sliced once as a check. The parts are drawn from the PCB file and from the caliper readings in `drezimo_case/measurements.py`; `docs/project.md` (section 7) says how.

## Building the firmware

Requires [`arduino-cli`](https://arduino.github.io/arduino-cli/) (`brew install arduino-cli` on macOS). The core and library versions are pinned in `firmware/drezimo/sketch.yaml` and downloaded on the first build.

```sh
./firmware/upload.sh          # build, then upload to the connected board
./firmware/build.sh --bundle  # build, then put the firmware into the app
```

The script works with the firmware running (it sends `BOOT` to reach the bootloader) or with the board already in bootloader mode: a blank module, or one plugged in while holding BOOT. It uploads with `picotool`; on macOS, copying the `.uf2` onto the RPI-RP2 drive can hang. It also sets the name the PC shows for the device: **Drezimo Soundboard**.

The app carries the firmware (`app/src-tauri/firmware/drezimo-<version>.uf2` and `.bin`) and updates every board with an older one as soon as it connects, over the USB serial link: nothing shows on the PC. After changing the firmware, raise `FIRMWARE_VERSION` in `firmware/drezimo/drezimo.ino` and run `build.sh --bundle`; the app's build stops while the two versions differ.

## Building the app

Requires [Rust](https://rustup.rs/), Node.js and Yarn 1, plus Tauri's [system prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
cd app
yarn install
yarn tauri dev     # run with live reload; the app lives in the menu bar / notification area
yarn tauri build   # the Windows installer, or the macOS app (its disk image: see the Release workflow)
cd src-tauri && cargo test
```

The Voicemod client key is built into the app. Request your own at [control-api.voicemod.net](https://control-api.voicemod.net/), then copy `.env.example` to `.env` at the repository root (git ignores it) and set `VOICEMOD_CLIENT_KEY`, or set it in the environment. Without it the app builds and runs, but cannot reach Voicemod.

A build made this way does not update itself: only the published ones do. To publish a version, raise `version` in `app/src-tauri/tauri.conf.json`, bring it to `main` and run **Actions → Release**, which builds both platforms and publishes them together, with what is new in one short line in its **notes** field, if anything: the installed apps show it once they have updated, unless the version has its own news in `app/src/news/changelog.tsx`, shown in a dialog in the app's language. The workflow needs three repository secrets: `VOICEMOD_CLIENT_KEY`, and the updater's private key and password as `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (made with `yarn tauri signer generate`; the public key is in `tauri.conf.json`).

Close the simulator page before running the app: only one program at a time can hold the board's serial port.

## Tools

```sh
pip install -r requirements.txt
python tools/voicemod_log_bridge.py   # live playback state on ws://localhost:59200
```

Open `simulator/dummy-board.html` in a browser to try the board without hardware.

## License

- Everything but the hardware design (the app, firmware, simulator, tools, `hardware/scripts/`, logo and docs): [MIT](LICENSE).
- Hardware design (`hardware/pcb/`, `hardware/lib/`, `hardware/enclosure/`): [CERN-OHL-P-2.0](hardware/LICENSE).
- Fonts: Silkscreen on the display and Inter in the PC overlay, both under the SIL Open Font License, with their licences in `app/src-tauri/src/display/` and `app/src-tauri/src/overlay/`.
- The firmware image in `app/src-tauri/firmware/` is built from `firmware/` with the Arduino core for RP2040 (LGPL-2.1) and the libraries pinned in `firmware/drezimo/sketch.yaml` (Adafruit NeoPixel, LGPL-3.0; U8g2, BSD-2-Clause).

Voicemod is a trademark of its owner. This project is independent and not affiliated with Voicemod.
