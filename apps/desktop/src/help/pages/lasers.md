# Lasers

> A laser can injure eyes. Hertz helps, but it never replaces the key switch, the interlock, an emergency stop or a safe
> installation, and a laser must never point at people. When the DMX signal is lost, the laser itself decides what it does.

> The laser functions have not been tried with a real laser yet.

- Lasers are off whenever a show opens. Hold **Lasers off** for a moment to let them give light, and press **Cut lasers** to
  turn all of them off. **Blackout** and **Stop all** do that too.
- Hertz also turns them off when it closes, and before an output stops or goes somewhere else. Removing a laser, or changing its
  address or mode, cuts all lasers. None of this works if the computer or the network fails.
- **Functions** says why a laser gives no light, and its faders stop where the limits do. A position and the movement on the same
  channel share one card. **Size** stays locked until you choose in the limits which end of it is larger.
- **Properties** holds the limits of each laser: the largest size, the area its patterns may move in, the highest brightness where
  the laser can be dimmed, and whether its own programs may run. They are applied to the finished DMX values, so no scene, effect,
  flash button or controller gets past them. Undo leaves them alone.
- If the library does not know that a light is a laser, tick **Treat as a laser**.

## Where to find it

**Lasers off** stands at the top right, but only when the show has a laser. The limits are in [Properties](panel:properties), below
the address, after you select the laser. Set them while the beam points at a wall with nobody near it.
