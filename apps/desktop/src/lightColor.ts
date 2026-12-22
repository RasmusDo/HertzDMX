/** Lights that follow each other get very different hues, and a light keeps its hue as long as it is in the project. */
export const hueOf = (fixture: number) => Math.round((fixture * 137.508) % 360);
