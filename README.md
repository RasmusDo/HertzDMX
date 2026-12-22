# Hertz

[![Check and build](https://github.com/RasmusDo/HertzDMX/actions/workflows/check.yml/badge.svg)](https://github.com/RasmusDo/HertzDMX/actions/workflows/check.yml)
[![Latest release](https://img.shields.io/github/v/release/RasmusDo/HertzDMX?include_prereleases&label=release)](https://github.com/RasmusDo/HertzDMX/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/RasmusDo/HertzDMX/total)](https://github.com/RasmusDo/HertzDMX/releases)
[![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue)](LICENSE)

Hertz is a free, open-source DMX lighting control program for Windows and macOS. Patch your lights, build scenes and
effects in step with the music, and run the whole show from touch pages, a keyboard or MIDI controllers.

> [!NOTE]
> Hertz is in early development. Features and project files can still change, and parts of it have not been tried with
> real hardware yet. Automatic backups and undo help, but always try everything well before the show.

<!-- SCREENSHOTS — capture them, save them in docs/screenshots/, then remove the tips and this comment.

     Windows: Win+Shift+S for stills, ScreenToGif (https://www.screentogif.com) for GIFs.
     macOS: Cmd+Shift+5 for stills and recordings, Kap (https://getkap.co) for GIFs.
     Keep each GIF a few seconds and below about 10 MB, and crop to the Hertz window.

<h2>Screenshots</h2>

<table>
  <tr><td><img src="docs/screenshots/control.png" alt="The Control tab, with the stage view and an effect" width="420"></td>
       <td><img src="docs/screenshots/touch.gif" alt="A Touch page, with a scene started from a large button" width="420"></td></tr>
  <tr><td><img src="docs/screenshots/autoscript.png" alt="Autoscript, with looks it made from the patched lights" width="420"></td>
       <td><img src="docs/screenshots/dj-sync.png" alt="DJ sync, following the tempo of an XDJ-AZ" width="420"></td></tr>
</table>
-->

## Get Hertz

No programming knowledge and no build tools needed — just download the ready-made installer.

1. Go to the [latest release](https://github.com/RasmusDo/HertzDMX/releases/latest).
2. Download the file for your system:
   - **Windows:** the `.exe` installer
   - **macOS:** the `.dmg` image
3. Open what you downloaded and follow the setup.

> [!IMPORTANT]
> The installers are not signed yet. Windows may show **Windows protected your PC**: choose **More info** and then
> **Run anyway**. On a Mac, right-click Hertz in **Applications** the first time and choose **Open**.

When Hertz starts, press `F1` and open **Your first show**. It takes you from an empty project to a scene on a large
button, and needs no lights: a generic *Dimmer + RGB* fixture is enough to try everything on the stage view.

## What Hertz can do

**Patch and control**

- Patch generic fixtures and see which addresses are in use or clash.
- Control lights with faders, a color picker and a pan/tilt pad, with undo and redo.
- Arrange lights on a stage view that draws each kind of light, with its live color and where it points.

**Scenes, effects and timelines**

- Scenes in folders, sorted by dragging. A pressed scene takes over the lights and functions it sets, and leaves the rest
  running.
- Scenes with steps, linked presets, effects, masters and tap tempo.
- Effects on one timeline in beats: select lights on the stage, paint colors on the beats, pick how it moves across the
  lights, and save it as a scene.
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
- Send up to 256 universes over Art-Net and sACN, 40 times a second, with a status for every output.
- Follow the beat of a DJ on CDJs or an XDJ-AZ over PRO DJ LINK.

**Projects and backups**

- Save and open `.hertz` project files. Each one holds everything the show needs, so a show made on Windows opens on
  macOS.
- Automatic backups. After a crash, Hertz offers the changes that were not saved, up to the last 10 seconds.
- A dark look with an accent color you choose under **File > Accent color**. It starts out green.
- The manual inside the app, also without the internet.

## Learn Hertz

Every feature has its own guide inside the app: press `F1` or open the Help menu. The same pages live in this repository,
in [`apps/desktop/src/help/pages`](apps/desktop/src/help/pages):

- [Your first show](apps/desktop/src/help/pages/first-show.md) — from an empty project to a scene on a large button, no
  lights needed.
- [Connect your lights](apps/desktop/src/help/pages/output.md) — Art-Net and sACN step by step, and what the status under
  each output means.
- [Autoscript](apps/desktop/src/help/pages/autoscript.md) — looks made from your lights and where they stand, also along a
  whole song.
- [Follow a DJ](apps/desktop/src/help/pages/dj.md) — CDJs and the XDJ-AZ over PRO DJ LINK.
- [Lasers](apps/desktop/src/help/pages/lasers.md) — safety, limits, and how Hertz cuts them.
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

Lasers stay off whenever a show opens, and **Cut lasers** turns every one of them off at any moment. **Properties** holds
the limits of each laser — the largest size, the area its patterns may move in, the highest brightness and whether its own
programs may run. The limits are applied to the finished DMX values, so no scene, effect, flash button or controller gets
past them. The rest stands in the [built-in guide to lasers](apps/desktop/src/help/pages/lasers.md).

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

Hertz is in early development, and help is welcome — you do not need to write Rust or React to make it better.

- **Try it with real lights.** Much of Hertz has never been tried with real hardware. A report of what works and what
  does not, with the lights, the version and what you saw, is worth a lot — see
  [what has not been tried yet](apps/desktop/src/help/pages/untested.md).
- **Report bugs and rough edges** in [the issue tracker](https://github.com/RasmusDo/HertzDMX/issues). Say what you did,
  what you saw and what you expected; a screenshot of the problem often says more than words.
- **Improve the manual.** The help pages are plain Markdown in
  [`apps/desktop/src/help/pages`](apps/desktop/src/help/pages). A topic that is missing, a sentence that is wrong —
  everything helps.
- **Add or fix a fixture.** The fixture library comes from the
  [Open Fixture Library](https://open-fixture-library.org), so new and corrected profiles belong there, under the MIT
  licence, and Hertz picks them up.
- **Write code.** Look through [the issues](https://github.com/RasmusDo/HertzDMX/issues) for something to pick up, and
  open an issue first for something bigger, so no work is wasted. Then read [Build from source](#build-from-source) and
  [How the code is arranged](#how-the-code-is-arranged).

Before you send a pull request, run the checks: `cargo test`, `cargo clippy --all-targets -- -D warnings` and
`cargo fmt --all --check`, and in `apps/desktop` `npm test` and `npm run build`.

## How the code is arranged

| Folder | What it does |
| --- | --- |
| `crates/hertz-model` | Shared types: fixtures, patch, presets, scenes, effects, project |
| `crates/hertz-fixtures` | Fixture library, imports and GDTF Share |
| `crates/hertz-engine` | Owns the show, plays scenes and effects and renders DMX on its own thread |
| `crates/hertz-autoscript` | Makes looks from the lights and where they stand |
| `crates/hertz-audio` | Plays the sound of timelines, draws waveforms, measures loudness and finds the tempo |
| `crates/hertz-output` | Art-Net and sACN |
| `crates/hertz-control` | MIDI controllers and keyboard: learning, mappings, layers and controller lights |
| `crates/hertz-sync` | Follows DJ players over PRO DJ LINK |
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
