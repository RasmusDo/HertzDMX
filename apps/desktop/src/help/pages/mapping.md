# Keys and MIDI controllers

A key on the keyboard, or a button, fader or knob on a MIDI controller, can do what a button on the screen does.

> No one has tried Hertz with a real MIDI controller yet, only with simulated MIDI. The keyboard works.

## The quick way

1. Right-click a scene, or a button or fader on the [Touch](tab:touch) tab, and choose **Map to a key or MIDI**.
2. Press the key, or move the fader or knob you want to use.
3. Press **Done**. The key now stands in the corner of the button.

If the key already does something else, Hertz asks what you want. Right-click again to remove a mapping.

## All mappings in one list

[Control mapping](panel:controls) in Setup shows every mapping. **Add mapping** waits for a key or a control, and you choose what it
does in the list. There you also find things that have no button on the screen, such as half and double tempo.

- **On while held** makes a button work only while you hold it. A scene then lies on top, and what was running comes back when you
  let go.
- **Pick up** makes a fader wait until it reaches the current level, so that the lights never jump.
- **Feedback** shows the state on the controller, with its lights or motor faders.

## Layers

A layer gives the same keys and controls a second job while it is on. Press **Add layer**, and choose the layer in the row of a
mapping. A mapping can also switch the layer on and off.

Keys work while a Hertz window is in front, and not while you type in a field.
