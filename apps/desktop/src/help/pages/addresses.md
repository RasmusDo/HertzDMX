# Addresses and the DMX map

The panel [DMX universe](panel:universe) in Setup shows all 512 addresses of one universe. Choose which one under **Universe**.

- **Lights** shows which light uses each address. Every light has its own color.
- **Values** shows the number that Hertz sends to each address right now, and what decides it: a scene, the values you set by
  hand (the programmer), or a held button.

Point at an address to see its light, its channel and its value.

## Move lights

Drag a light on the map to move it. Hold `Shift` or `Ctrl` and click to pick several, then drag them together. `Escape` puts
them back while you drag.

To type an address instead, select the light and open [Properties](panel:properties). With several lights selected,
**Readdress** gives them addresses one after another, in the order you picked them.

## When addresses clash

An address that two lights use is red on the map and in the Patchlist. Move one of them. Two lights may share an address on
purpose only if they are the same kind and should always do the same.

After you change an address in Hertz, set the same address on the light itself.
