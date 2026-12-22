# When something does not work

## The lights give no light

1. Look at the stage view in Hertz. If the lights are on there, the problem is between Hertz and the lights, so go on with step 4.
2. Check that **Blackout** and **Blind** are not pressed, and that the grand master at the top right is not at 0%.
3. Many lights need both a color and a dimmer. Set **Dimmer** to full under Functions.
4. Read the status at the bottom left of the window. It should be green, which means that Hertz is sending. If it says
   "No DMX output set up", see [Connect your lights](help:output).
5. Check that the mode and the address on the light itself are the same as in the [Patchlist](panel:patchlist).
6. Select the light and press **Highlight** to try only that one.

## A scene seems to do nothing

What you set by hand stays on top of scenes. Press **Clear** in the row of tools.

## A laser stays dark

Lasers are off whenever a show opens. Hold **Lasers off** at the top right. See [Lasers](help:lasers).

## An effect cannot be pressed

Select lights first. An effect is also gray when the selected lights cannot do it, such as a path for lights without pan and
tilt.

## The light does the wrong thing

Usually the **Mode** in Hertz and on the light are not the same. If a moving head moves the wrong way, turn pan or tilt around
in [Properties](panel:properties).

## A panel or button is gone

Choose the panel in the **Window** menu, or press the name of a layout in the row of tools to put every panel back.

## The lights and the sound are not together

Change **Light delay in milliseconds**, under **Sound settings** in the **Edit** menu of the timeline, or under [DJ sync](dialog:dj) when you
follow a DJ.
