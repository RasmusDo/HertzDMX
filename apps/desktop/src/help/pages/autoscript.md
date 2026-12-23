# Autoscript

Autoscript makes groups, presets, scenes and effects from your lights and where they stand on the stage view.

1. Add your lights and place them on the stage view as they stand in the room. The top is the back of the stage.
2. Open [Autoscript](panel:autoscript) from the row of tools.
3. Under **What to make**, choose **Whole looks** and their kinds: **Calm**, **Groove**, **Build-up**, **Drop**, **Peak** or
   **Strobe**.
4. Choose **Color schemes**, or make one with **Own colors**.
5. Press a look in the list to see it on the small stage. Nothing reaches your lights or your show yet. **Another one** gives other
   patterns, and the same number always gives the same ones.
6. Press **Add to the show**. One undo takes everything away again.

What you get are ordinary scenes and presets that you can change. For lights that move, all looks use the position presets
Forward, Fan out, Cross, Straight up and Crowd. Aim those five at your real stage first, and every look follows.

**Loops to play on top of other scenes** adds scenes that only move the lights or change the dimmer.

Smoke machines are left out. Lasers only get looks of their own, see below.

Autoscript looks at what each light can do:

- UV lights get a look of their own, "blacklight", which leaves the other lights low. Color lights with UV lamps join in.
- Lights with zoom are wide in calm looks and narrow in loud ones. They close bar by bar in a build-up.
- Bars and strobes that only tilt move with the moving heads, and the heads of a spider light move one after another.
- Heads that can turn without an end do so in drops and in "tornado".

## Lasers

When the show has a laser, **Laser looks** adds scenes for it in the folder Lasers: patterns, slow movements, turning, size and
colors. Untick it to leave lasers out. No other look uses a laser, and these scenes play until you stop them.

> They give no light until you [turn the lasers on](help:lasers) yourself. Set the limits of each laser first, because the
> looks fill the area and the size that you allow. Hertz does not know what each pattern looks like, so watch every look
> on a wall with nobody near it before the show.

Built-in programs of the laser are never used, and nothing flashes fast. If the size is locked in the limits, there is no look
that changes it. Lasers are left out when their channels do not say how to turn them off or where their patterns are, and so
are bars that have a laser and other lights in one.

## Only for some lights

Select lights on the stage view, right-click one of them and choose **Autoscript for these lights**. You can also press
**Selected** and **Single functions** in the panel. Each scene then does one thing for these lights:

- **Movement**: fans, snaps, sweeps, waves, ballyhoo, can-can and fly-outs, and "Roll" for heads that turn without an end.
- **Zoom and gobos**: also prisms, for lights that have them.
- **Dimmer**: pulses, chases, and drum patterns such as "Kick and snare" and "Half-time".
- **Strobe**: all together, in turns, at random or on the snare.
- **Color**: single colors, color changes and chases.

Combine them as you like. A new movement replaces the one before, and the dimmer, strobe and colors go on. **Speed** makes them
half or twice as fast as the beat. Movements are not visible until the lights are on, for example with "Full" from **Dimmer**.

## Moving heads

Autoscript tells beams, spots and washes apart by what they are called and what they can do. Beams move the furthest and get their
prism in drops. Spots move less and show gobos. Washes take twice the time when there are other moving heads.

**Delay between moving heads** lets each head follow the one next to it, so that the beams trail each other. **None** moves them all
at once, and **Long** keeps them one beat apart.

## Buttons on a Touch page

Choose a page under "Buttons for them on" before you add the looks, or a new page. Every look gets a button, and so does every
palette. A strobe from **Single functions** flashes for as long as you hold its button. When the page is full, the rest goes on
new pages.

## Colors

With **One set for all palettes**, there is one set of looks, and every color scheme becomes a palette. [Turn a palette on](help:touch),
and all looks change to its colors. White strobes stay white. **A set for each scheme** makes all looks again for every scheme. Along a song
it always does that, so that the colors change with the music.

## Build-ups and drops

A build-up gets faster and brighter for four bars and ends with one dark beat. A drop then hits for four bars. Every kind of light
does what suits it:

- Strobes flash in bursts, or one after another. Without any, the color lights flash instead.
- Blinders and lamps on a dimmer hit once and die away slowly, because they cannot go dark quickly.
- Moving heads jump to a new position with every hit.
- Color lights keep the colors and pulse on the beat.

A strobe with a white bar and color segments, such as the Varytec NerveStrobe HP or the GLP JDC1, does both at once: the bar
flashes and the segments keep the colors. The loop "White bars on the snare" flashes only the bars, on top of any other scene.
With **Strobe** ticked there is also "White bars 12 a second".

> A JDC1 that was added to a show before Hertz knew its bar still lights the bar with every color. Remove it and add it again.

Some looks follow the drums of drum and bass. "two-step" and "roller" hit the snare on 2 and 4, and "halftime" waits for 3.

To play them by hand, start the build-up on the first beat of a bar and press the drop when the music drops.

## Lights with several zones

Some lights have parts that can show different things, such as pixel bars. Waves, chases, sparkles, colors and strobes then run
through all the zones along the stage, and not only from light to light. One pixel bar is enough for most looks.

Lights with three or more zones also get patterns that run inside each light:

- "zone ripple" runs from the middle of each light to its edge.
- "zone spin" goes around in a panel or a ring, and from end to end in a bar. Every other light runs the other way.
- "zone rain" falls through panels and upright bars.
- "zone theater" lights every fourth zone, and they all move on together.
- "zone drums" hits the kick in the middle of each light and the snare at its edge.

There is more for them:

- Every color scheme with more than one color gets a preset such as "Ocean on zones", which gives neighboring zones different colors.
- **Single functions** also has "Zone colors", "Zone color swap" and "Every other zone" for them.
- To use only some zones, select them on the stage view and choose **Autoscript for these zones**. The other zones stay as they are.

Choose a mode with many zones when you add the light, because a mode with few channels has only one or two.

## Strobe speed

Under **Strobe speed**, choose **Gentle**, **Medium**, **Fast** or **Fastest**, or type how often the lights flash in a second.
Fast is about four flashes per beat of drum and bass.

> Fast flashing can trigger seizures in people with photosensitive epilepsy. Four flashes per second or slower is the usual advice
> for an audience. Warn people at the door when you use faster strobes.

The speed stays the same at any tempo. Looks that are already in the show keep the speed they were made with. The
[speed master](help:masters) makes strobes faster too.

## Along a song

1. Add a sound file to [a timeline](help:timeline) first. Hertz finds the tempo by itself, for music with a steady beat.
2. In Autoscript, choose the timeline under **Along a song**. Hertz listens for the quiet and the loud parts and chooses looks for
   each. Before a loud part comes a build-up, and the loud part begins with a drop.
3. Press a part of the song to change its energy, or a look below it to see it.
4. Press **Add to the timeline**. The looks go on a new lane at the top, and nothing else changes.

If the looks change on the wrong beat, press **One beat later**. If they are twice as fast or slow as the music, use **½** or
**×2**.

With **Looks in the show**, Hertz places the looks you added before, with your changes. It finds them by their names.
