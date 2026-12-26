# Hertz

[![Discord](https://img.shields.io/badge/Discord-join_chat-5865F2?logo=discord&logoColor=white)](https://discord.gg/qwN2dpqXQ8)
[![Check and build](https://github.com/RasmusDo/HertzDMX/actions/workflows/check.yml/badge.svg)](https://github.com/RasmusDo/HertzDMX/actions/workflows/check.yml)
[![Latest release](https://img.shields.io/github/v/release/RasmusDo/HertzDMX?include_prereleases&label=release)](https://github.com/RasmusDo/HertzDMX/releases)
[![Downloads](https://img.shields.io/github/downloads/RasmusDo/HertzDMX/total)](https://github.com/RasmusDo/HertzDMX/releases)
[![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue)](LICENSE)

Hertz is a free, open-source DMX lighting control program for Windows and macOS. It is in early development: features and
project files can still change, and much of it has not been tried with real hardware yet. Automatic backups and undo help,
but try everything before the show.

Join the [Discord](https://discord.gg/qwN2dpqXQ8) to talk about features and bugs, or to ask how something works.

## Screenshots

<table>
  <tr><td><img src="docs/screenshots/control.png" alt="The Control tab, with the effect library, the stage view and a timeline of effects" width="420"><br>Give lights an effect in beats</td>
       <td><img src="docs/screenshots/touch.gif" alt="A Touch page, with scenes and palettes started from large buttons" width="420"><br>Run the show from large buttons</td></tr>
  <tr><td><img src="docs/screenshots/autoscript.png" alt="Autoscript, with looks it made from the lights in the show" width="420"><br>Let Autoscript make the looks</td>
       <td><img src="docs/screenshots/setup.png" alt="The Setup tab, with the DMX universe, the patch and the functions of a light" width="420"><br>Patch your lights</td></tr>
</table>

Three small shows, made with Autoscript and played on the stage view:

<img src="docs/screenshots/show-sunset.gif" alt="Orange, pink and purple waves over moving heads, pixel bars and washes" width="850">

<img src="docs/screenshots/show-neon.gif" alt="Pink and cyan running over the lights while the moving heads circle" width="850">

<img src="docs/screenshots/show-ocean.gif" alt="Blue and cyan drifting slowly over the lights" width="850">

## Download

Download the installer from the newest [release](https://github.com/RasmusDo/HertzDMX/releases): the `.exe` for
Windows, the `.dmg` for macOS. The installers are not signed. Windows answers with **Windows protected your PC**: choose
**More info** and then **Run anyway**. On a Mac, right-click Hertz in **Applications** the first time and choose **Open**.

Press `F1` for the manual. It starts with **Your first show**, which you can follow without lights connected.

## What works today

**Patch and control**

- Patch generic fixtures and see which addresses are in use or clash.
- Control lights with faders, a color picker and a pan/tilt pad, with undo and redo.
- Arrange lights on a stage view that draws each kind of light, with its live color and where it points.

**Scenes, effects and timelines**

- Scenes in folders, sorted by dragging. A pressed scene takes over the lights and functions it sets, and leaves the rest
  running.
- Scenes with steps, linked presets, effects, masters and tap tempo.
- Effects on a timeline in beats: every light or group you select gets its own track. Press chases, colors, palettes and
  movement in the library, drag them to the beats where they play, and save it all as a scene.
- Patterns inside lights: run an effect through the zones of each light, make one picture over all of them, or give outer
  and inner zones or the bar of a strobe light a track of their own.
- Timelines that hold scenes and sound, with the lights in step with what comes out of the speakers.

**Touch**

- Three tabs along the top: **Setup** for the patch, **Control** for scenes and effects, and **Touch** with large buttons
  and faders for running the show.
- Touch pages of your own: start from a ready-made page, then drag scenes, faders and the stage view where you want them.
- The stage view in a window of its own, for a second screen.
- Keys and MIDI buttons and faders for anything on a Touch page: right-click it, then press the key or move the fader.

**Automation, output and sync**

- Autoscripting: Hertz makes groups, presets, scenes and effect loops from what your lights can do and where they stand
  on the stage view, for you to change.
- Build-ups and drops in which every kind of light does what suits it, with strobes as fast as you choose.
- Moving head animations for beams, spots and washes, with a delay between the heads so that the beams trail each other.
- Pixel bars, strobes and other lights with zones: effects run through the parts, and you can correct a light that Hertz
  has wrong.
- Palettes that play all your scenes in other colors.
- Autoscript for the lights you select: movement, dimmer, strobe or color, with buttons for all of it on a Touch page.
- Send up to 256 universes over Art-Net and sACN, 40 times a second, with a status for every output.
- Follow the beat of a DJ on CDJs or an XDJ-AZ over PRO DJ LINK.
- Live visuals: listen to the music through a microphone, find its tempo, and pick effects for calm parts, build-ups and drops.
- Let Claude or another AI app build scenes, presets and Touch pages in the open project over MCP, while you watch.

**Files and backups**

- Save and open `.hertz` project files. Each one holds everything the show needs, so a show made on Windows opens on
  macOS.
- Automatic backups. After a crash, Hertz offers the changes that were not saved, up to the last 10 seconds.
- A dark look with an accent color you choose under **File > Accent color**. It starts out green.
- The manual inside the app, also without the internet.

## Guides

Every topic has a page inside the app, also without the internet: press `F1` or open the Help menu. The same pages stand
in this repository, in [`apps/desktop/src/help/pages`](apps/desktop/src/help/pages):

- [Your first show](apps/desktop/src/help/pages/first-show.md) — from an empty project to a scene on a large button.
- [Connect your lights](apps/desktop/src/help/pages/output.md) — Art-Net and sACN step by step, and what the status under
  each output means.
- [Autoscript](apps/desktop/src/help/pages/autoscript.md) — looks made from your lights and where they stand, also along a
  song.
- [Live visuals](apps/desktop/src/help/pages/microphone.md) — lights that react to the music in the room.
- [Follow a DJ](apps/desktop/src/help/pages/dj.md) — CDJs and the XDJ-AZ over PRO DJ LINK.
- [Build with an AI agent](apps/desktop/src/help/pages/agents.md) — connect an AI app over MCP, and what it can and cannot do.
- [Lasers](apps/desktop/src/help/pages/lasers.md) — safety, limits, and when a laser gives no light.
- [Keyboard shortcuts](apps/desktop/src/help/pages/shortcuts.md) — every key in one place.

## Fixture libraries

Hertz comes with the fixtures of the [Open Fixture Library](https://open-fixture-library.org), which many people
made together under the MIT licence. It also reads GDTF files, and can search [GDTF Share](https://gdtf-share.com)
for more. That needs a free GDTF Share account of your own. Hertz sends your password only to GDTF Share and does not
save it.

<img src="apps/desktop/src/assets/gdtf.svg" alt="GDTF" width="48"> Powered by GDTF

## Lasers

A laser can injure eyes. Hertz helps, but it never replaces the key switch, the interlock, an emergency stop or a safe
installation, and a laser must never point at people.

Lasers are off whenever a show opens; hold **Lasers off** for a moment to let them give light, and press **Cut lasers**
to turn all of them off. **Properties** holds the limits of each laser — the largest size, the area its patterns may move
in, the highest brightness — applied to the finished DMX values, so that no scene, effect, flash button or controller
gets past them. The [laser guide](apps/desktop/src/help/pages/lasers.md) has the rest, and where each setting stands.

## Build from source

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

## Contributing

Hertz is in early development, and help is welcome, with code and without.

- **Test it with real hardware.** Much of Hertz has never been tried with real lights; see
  [what has not been tried yet](apps/desktop/src/help/pages/untested.md). Say what worked, what did not, and with which
  fixture and version.
- **Report bugs and rough edges** in [the issue tracker](https://github.com/RasmusDo/HertzDMX/issues): what you did, what
  you saw, what you expected.
- **Improve the manual.** The help pages are plain Markdown in
  [`apps/desktop/src/help/pages`](apps/desktop/src/help/pages).
- **Fix a fixture** in the [Open Fixture Library](https://open-fixture-library.org), under the MIT licence; Hertz bundles
  its fixtures from there.
- **Write code.** Pick an issue, and open one first for anything bigger, so no work is wasted. Then read
  [Build from source](#build-from-source) and [How the code is arranged](#how-the-code-is-arranged).

Before a pull request, run `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --all --check`, and
in `apps/desktop` `npm test` and `npm run build`.

## How the code is arranged

| Folder | What it does |
| --- | --- |
| `crates/hertz-model` | Shared types: fixtures, patch, presets, scenes, effects, project |
| `crates/hertz-fixtures` | Fixture library, imports and GDTF Share |
| `crates/hertz-engine` | Owns the show, plays scenes and effects and renders DMX on its own thread |
| `crates/hertz-autoscript` | Makes looks from the lights and where they stand |
| `crates/hertz-audio` | Plays the sound of timelines, draws waveforms, measures loudness, finds the tempo and listens to a microphone |
| `crates/hertz-output` | Art-Net and sACN |
| `crates/hertz-control` | MIDI controllers and keyboard: learning, mappings, layers and controller lights |
| `crates/hertz-sync` | Follows DJ players over PRO DJ LINK |
| `crates/hertz-agent` | Lets AI agents read and edit the open show over MCP |
| `crates/hertz-project` | Saves, opens and upgrades `.hertz` files, and keeps backups |
| `apps/desktop/src-tauri` | Desktop app that connects the engine and the interface |
| `apps/desktop/src` | Interface in React |

The help pages are Markdown files in `apps/desktop/src/help/pages`, one for each topic. When you change a feature, correct its
page too. Names in **bold** are what stands on the screen, and a test fails when one of them is no longer in the app.

The engine is the only owner of show state. The interface sends commands and draws the snapshots it gets back.

## Licence

Hertz is free software under the [GNU General Public Licence, version 3](LICENSE). The fixture definitions it ships with
come from the [Open Fixture Library](https://open-fixture-library.org), under the MIT licence.

Art-Net™ Designed by and Copyright Artistic Licence.
