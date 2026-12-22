# Hertz

Hertz is a DMX lighting control program for Windows and macOS. It is in early development.

What works today:

- Patch generic fixtures and see which addresses are in use or clash.
- Control lights with faders, a color picker and a pan/tilt pad, with undo and redo.
- Three tabs along the top: Setup for the patch, Control for scenes and effects, and Touch with large buttons and faders
  for running the show.
- Touch pages of your own: start from a ready-made page, then drag scenes, faders and the stage view where you want them
- Effects on one timeline in beats: select lights on the stage, paint colors on the beats, pick how it moves across the
  lights, and save it as a scene
- A pressed scene takes over the lights and functions it sets, and leaves the rest running
- Scenes in folders, sorted by dragging
- The stage view in a window of its own, for a second screen
- Keys and MIDI buttons and faders for anything on a Touch page: right-click it, then press the key or move the fader
- Arrange lights on a stage view that draws each kind of light, with its live color and where it points.
- Scenes with steps, linked presets, effects, masters and tap tempo.
- Follow the beat of a DJ on CDJs or an XDJ-AZ over PRO DJ LINK.
- Autoscripting: Hertz makes groups, presets, scenes and effect loops from what your lights can do and where they stand on
  the stage view, for you to change. See [Make looks automatically](#make-looks-automatically).
- Timelines that hold scenes and sound, with the lights in step with what comes out of the speakers.
- Send up to 256 universes over Art-Net and sACN, 40 times a second, with a status for every output.
- Save and open `.hertz` project files. Each one holds everything the show needs, so a show made on Windows opens on
  macOS.
- A dark look with an accent color you choose under **File > Accent color**. It starts out green.
- Help inside the app, also without the internet: press `F1` or open the Help menu.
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

## Make looks automatically

1. Add your lights and place them on the stage view as they stand in the room. The top is the back of the stage.
2. Open **Window > Autoscript** and choose color schemes and the kinds of looks.
3. Press a look to see it on the small stage. Nothing reaches your lights or your show yet. Another variation gives other
   patterns, and the same number always gives the same ones.
4. Press **Add to the show**. One undo takes everything away again.

The results are ordinary groups, presets, palettes and scenes. All looks link to the position presets **Forward**,
**Fan out**, **Cross** and **Straight up**, so aim those at your real stage first and every look follows. The scenes in the
folder **Loops** only move the lights or change the dimmer, to play on top of other scenes. Lasers and smoke machines are
left out. Lights with several pixels get one color for the whole light.

### Build-ups, drops and strobes

A build-up gets faster and brighter for four bars and ends with one dark beat. A drop then hits for four bars, and every
kind of light does what suits it: strobes flash in bursts, blinders hit and die away, moving heads jump to a new position
and color lights pulse on the beat.

**Strobe limit** sets how many times a second the lights may flash. It starts at 4, the usual advice for an audience,
because faster flashing can trigger seizures in people with photosensitive epilepsy. Lasers never take part.

### Along a song

1. Add a sound file to a new timeline. Hertz finds the tempo and the first bar by itself, for music with a steady beat.
   If it counts wrong, correct it under **Along a song** in Autoscript: half or double the tempo, or start the
   bars one beat later. You can also type the tempo or tap along on the timeline.
2. In **Autoscript**, choose the timeline under **Along a song**. Hertz listens for the quiet and the loud parts and
   chooses calm, groove or peak looks for each.
3. Press a part to give it another energy, or a look below it to see it. A build-up leads into the loud parts, and
   they begin with a drop. Leave out **Build-up** or **Drop** if you do not want them.
4. Press **Add to the timeline**. The looks go on a new lane at the top, as ordinary clips, and nothing else changes.

With **Looks in the show**, Hertz places the looks you added before, with your changes. It finds them by their names.

## Connect an Art-Net device

1. Connect the device and the computer to the same network.
2. Set the device to receive Art-Net and send DMX. On a PKNIGHT CR011R that is the "Artnet -> dmx" mode in its menu.
3. In Hertz, choose **DMX output** and press **Find devices**. Press **Use** next to your device, then **Save**. Hertz sends
   no DMX to it before that.

If your device is not in the list, enter its IP address and Art-Net universe yourself. The computer needs an address in the
same range. Art-Net counts universes from 0. If the device has a subnet setting, the number is subnet x 16 + universe.

The status under each output shows whether the device answers, and warns when it is set to another universe. If
Windows asks whether Hertz may use the network, allow it. On a Mac, allow Hertz under **Privacy & Security > Local
Network**.

Art-Net™ Designed by and Copyright Artistic Licence.

## Connect an sACN device

1. Connect the device and the computer to the same network, and set the device to an sACN universe. sACN counts
   universes from 1.
2. In Hertz, choose **DMX output**, set the protocol to **sACN** and enter that universe.

Hertz sends to every network the computer is connected to. If one of them is slow, such as Wi-Fi, choose the right one
under **Send to**. For a device on a network that does not pass on multicast, choose **One device** and enter its IP
address. When several consoles send the same universe, the device follows the one with the highest priority. sACN devices
do not report back, so the status only shows that Hertz is sending.

## Follow a DJ

The main tempo can follow players with PRO DJ LINK. It was built from the messages of an XDJ-AZ that plays from USB.
CDJs should work the same way, but nobody has tried them yet.

1. Connect the player and the computer to the same router with network cables. If the player shows an address that
   starts with 169.254, restart it with its cable plugged in.
2. On an XDJ-AZ, turn on **PRO DJ LINK mode** in the UTILITY screen. This turns off decks 3 and 4. Without it, Hertz only
   gets beats and tempo, and not the position, the master deck or what is on air.
3. Close rekordbox on the computer, because it uses the same network ports.
4. In Hertz, choose **DJ sync** next to the tempo and turn on **Follow the DJ**.

Hertz follows the master deck, or the deck you choose. When the music stops, the last tempo goes on. **÷2** and **×2** in
the Masters panel make the lights run at half or double the tempo of the DJ. Tracks need a beat grid from rekordbox.
While this is on, Hertz shows up on the network of the players as an extra player. It never controls them.

The **DJ decks** panel, in the Window menu, shows the title, the artist, the waveform and the phrases of each track. Hertz
reads them from the player, which has them from rekordbox. Phrases need the phrase analysis of rekordbox. This part was
built from descriptions of the protocol and has not been tried with a real player yet.

## Fixture libraries

Hertz comes with the fixtures of the [Open Fixture Library](https://open-fixture-library.org), which many people
made together under the MIT licence. It also reads GDTF files, and can search [GDTF Share](https://gdtf-share.com)
for more. That needs a free GDTF Share account of your own. Hertz sends your password only to GDTF Share and does not
save it.

<img src="apps/desktop/src/assets/gdtf.svg" alt="GDTF" width="48"> Powered by GDTF

## Lasers

A laser can injure eyes. Hertz helps, but it never replaces the key switch, the interlock, an emergency stop or a safe
installation, and a laser must never point at people. When the DMX signal is lost, the laser itself decides what it does.

- Lasers are off whenever a show opens. Hold **Lasers off** for a moment to let them give light, and press **Cut lasers**
  to turn all of them off. **Blackout** and **Stop all** do that too.
- Hertz also turns them off when it closes, and before an output stops or goes somewhere else. Removing a laser, or
  changing its address or mode, cuts all lasers. None of this works if the computer or the network fails.
- **Functions** says why a laser gives no light, and its faders stop where the limits do. A position and the movement on
  the same channel share one card. **Size** stays locked until you choose in the limits which end of it is larger.
- **Properties** holds the limits of each laser: the largest size, the area its patterns may move in, the highest
  brightness where the laser can be dimmed, and whether its own programs may run. They are applied to the finished DMX
  values, so no scene, effect, flash button or controller gets past them. Undo leaves them alone.
- If the library does not know that a light is a laser, tick **Treat as a laser**.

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

Run the checks with `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --all --check` and, in
`apps/desktop`, `npm test` and `npm run build`.
