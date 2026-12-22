/** Normal speed sits in the middle, with four times as fast at the top. */
export const speedAt = (place: number) => (place <= 0.5 ? place * 2 : 4 ** ((place - 0.5) * 2));
export const placeOf = (speed: number) => (speed <= 1 ? speed / 2 : Math.min(1, 0.5 + Math.log(speed) / Math.log(4) / 2));
