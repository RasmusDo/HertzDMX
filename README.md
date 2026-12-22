# Hertz

Hertz is a DMX lighting control program for Windows and macOS. It is in early development.

What works today:

- Patch generic fixtures and see which addresses are in use or clash.
- Control lights with faders, a color picker and a pan/tilt pad, with undo and redo.
- Arrange lights on a stage view that shows their live color.
- Scenes with steps, linked presets, effects, masters and tap tempo. The engine plays them, and their panels come next.
- Timelines that hold scenes and sound, with the lights in step with what comes out of the speakers. The engine plays
  them, and their panel comes next.
- Send DMX over Art-Net, 40 times a second.
- Save and open `.hertz` project files. Each one holds everything the show needs, so a show made on Windows opens on
  macOS.
- Automatic backups. After a crash, Hertz offers the changes that were not saved, up to the last 10 seconds.

## Run it

You need [Node.js](https://nodejs.org) 22 or newer, [Rust](https://rustup.rs) and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system. On Windows that is the
Microsoft C++ Build Tools, on macOS the Xcode Command Line Tools. Building on Linux also needs the ALSA development
files, `libasound2-dev` on Debian and Ubuntu.

```
cd apps/desktop
npm install
npm run app
```

The first start takes a few minutes, because Rust builds everything once. `npm run package` makes an installer.

## Connect an Art-Net device

1. Connect the device and the computer to the same network.
2. Set the device to receive Art-Net and send DMX. On a PKNIGHT CR011R that is the "Artnet -> dmx" mode in its menu.
3. Read the IP address, subnet and universe from the device. Your computer needs an address in the same range.
4. In Hertz, choose **DMX output** and enter the IP address and the Art-Net universe. Art-Net counts universes
   from 0. If the device has a subnet setting, the number is subnet x 16 + universe.

"Sending to" in the status bar means that Hertz is sending. Art-Net does not confirm that the device received it.

## Fixture libraries

Hertz comes with the fixtures of the [Open Fixture Library](https://open-fixture-library.org), which many people
made together under the MIT licence. It also reads GDTF files, and can search [GDTF Share](https://gdtf-share.com)
for more. That needs a free GDTF Share account of your own. Hertz sends your password only to GDTF Share and does not
save it.

<img src="apps/desktop/src/assets/gdtf.svg" alt="GDTF" width="48"> Powered by GDTF

## How the code is arranged

| Folder | What it does |
| --- | --- |
| `crates/hertz-model` | Shared types: fixtures, patch, presets, scenes, effects, project |
| `crates/hertz-fixtures` | Fixture library, imports and GDTF Share |
| `crates/hertz-engine` | Owns the show, plays scenes and effects and renders DMX on its own thread |
| `crates/hertz-audio` | Plays the sound of timelines and draws waveforms |
| `crates/hertz-output` | Art-Net |
| `crates/hertz-control` | MIDI controllers and keyboard: learning, mappings, layers and controller lights |
| `crates/hertz-project` | Saves, opens and upgrades `.hertz` files, and keeps backups |
| `apps/desktop/src-tauri` | Desktop app that connects the engine and the interface |
| `apps/desktop/src` | Interface in React |

The engine is the only owner of show state. The interface sends commands and draws the snapshots it gets back.

Run the checks with `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --all --check` and, in
`apps/desktop`, `npm test` and `npm run build`.
