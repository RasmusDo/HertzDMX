/** Normal speed sits in the middle, and 10 times as fast at the top. The same as on a MIDI fader, in `speed_at` of hertz-control. */
export const speedAt = (place: number) => (place <= 0.5 ? place * 2 : 1 + (place - 0.5) * 18);
export const placeOf = (speed: number) => (speed <= 1 ? speed / 2 : 0.5 + (speed - 1) / 18);
