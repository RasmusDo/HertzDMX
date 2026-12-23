import type { Effect, Snapshot } from "../types";
import { fixtureOf, zonesOf } from "../zones";
import { nextId, placed } from "./blocks";
import { made, presetOf, withColours } from "./looks";
import { canShow, functionsOf } from "./parts";
import type { Rgb } from "./shapes";
import { beats, withLength } from "./tracks";
import { pickZones, type ZoneSet, zonesIn } from "./zoneSets";

// Whole shows to start from. Each kind of light gets a part that suits it, and all of it can be changed on the timeline.

type Project = Snapshot["project"];
type Role = "heads" | "strobes" | "zoned" | "plain";

/** How a block differs from what the library gives. */
interface More {
  /** Beats for one round. */
  round?: number; colours?: Rgb[]; direction?: Effect["pattern"]["direction"]; repeat?: number; mirror?: boolean;
  /** For all zones as one picture, or whole lights. */
  over?: "stage" | "lights";
  /** Degrees from light to light, and every second light the other way. */
  offset?: number; alternate?: boolean;
  high?: number; fadeIn?: number; fadeOut?: number; from?: number; to?: number; size?: number;
}
type Block = [preset: string, start: number, length: number, more?: More];
type Part = [roles: Role[], zones: ZoneSet, blocks: Block[]];
export interface Whole { id: string; name: string; about: string; span: number; parts: Part[] }

const OCEAN: Rgb[] = [[0, 0.1, 1], [0, 0.6, 1], [0, 1, 0.7]];
const SUNSET: Rgb[] = [[1, 0.3, 0], [1, 0, 0.35], [0.7, 0, 1]];
const NEON: Rgb[] = [[1, 0, 0.8], [0, 1, 1]];
const ICE: Rgb[] = [[0.6, 0.85, 1], [0, 0.4, 1]];
const WHITE: Rgb[] = [[1, 1, 1]];

const GROOVE: Whole = { id: "groove", name: "Groove", about: "Comets, circles and two colors, for the main part of a song", span: 16, parts: [
  [["heads"], "all", [["wave", 0, 16], ["flow", 0, 16, { colours: OCEAN, over: "stage" }], ["circles", 0, 8], ["fan", 8, 8]]],
  [["zoned"], "all", [["comet", 0, 8, { round: 1 }], ["fill", 8, 4], ["bounce", 12, 4, { round: 1 }], ["swap", 0, 8, { colours: NEON }], ["flow", 8, 8, { colours: SUNSET }]]],
  [["strobes"], "segments", [["chase", 0, 16, { direction: "out" }], ["swap", 0, 16, { colours: NEON }]]],
  [["strobes"], "bar", [["wave", 12, 4, { round: 1, from: 0.2, over: "lights" }]]],
  [["plain"], "all", [["wave", 0, 16], ["flow", 0, 16, { colours: OCEAN }]]],
] };
const BUILD: Whole = { id: "build", name: "Build-up", about: "Gets brighter and faster over 16 beats", span: 16, parts: [
  [["heads"], "all", [["breathe", 0, 8, { from: 0.3 }], ["chase", 8, 8, { round: 1, from: 0.5 }], ["still", 0, 16, { colours: ICE }], ["sweep", 0, 8], ["sweep", 8, 8, { round: 4 }]]],
  [["zoned"], "all", [["fill", 0, 8, { round: 4, direction: "out" }], ["fill", 8, 4, { round: 2, direction: "out" }], ["fill", 12, 4, { round: 1, direction: "out" }], ["one", 0, 12, { colours: ICE.slice(1) }], ["one", 12, 4, { colours: WHITE }]]],
  [["strobes"], "segments", [["comet", 0, 8, { round: 4 }], ["comet", 8, 8, { round: 1 }], ["one", 0, 16, { colours: ICE.slice(1) }]]],
  [["strobes"], "bar", [["full", 8, 8, { from: 0.05 }]]],
  [["plain"], "all", [["full", 0, 16, { from: 0.1 }], ["liquid", 0, 16, { colours: OCEAN }]]],
] };
const DROP: Whole = { id: "drop", name: "Drop", about: "Bursts and fast heads, with the strobe bars at the end", span: 8, parts: [
  [["heads"], "all", [["chase", 0, 8, { round: 1, repeat: 2 }], ["swap", 0, 8, { colours: NEON }], ["fan", 0, 8, { round: 2 }]]],
  [["zoned"], "all", [["burst", 0, 6, { round: 1 }], ["bounce", 6, 2, { round: 0.5 }], ["swap", 0, 8, { colours: NEON }]]],
  [["strobes"], "segments", [["burst", 0, 8, { round: 1 }], ["swap", 0, 8, { colours: NEON }]]],
  [["strobes"], "bar", [["breathe", 0, 6, { round: 1 }], ["strobe", 6, 2]]],
  [["plain"], "all", [["chase", 0, 8, { round: 2, repeat: 2 }], ["swap", 0, 8, { colours: NEON }]]],
] };
const CALM: Whole = { id: "calm", name: "Calm", about: "Slow liquid color over everything", span: 32, parts: [
  [["heads", "zoned", "strobes", "plain"], "all", [["full", 0, 32, { high: 0.7 }], ["liquid", 0, 32, { colours: SUNSET, over: "stage" }], ["circles", 0, 32, { round: 16, size: 0.4 }]]],
  [["zoned"], "outer", [["sparkle", 8, 16, { round: 2, fadeIn: 4, fadeOut: 4 }]]],
] };
export const WHOLES = [GROOVE, BUILD, DROP, CALM];

function roleOf(project: Project, id: number): Role {
  const fixture = fixtureOf(project, id);
  if (canShow(project, [id], "position")) return "heads";
  if (zonesIn(project, fixture, "bar").length) return "strobes";
  return zonesOf(project, fixture).length ? "zoned" : "plain";
}

/** Lights of the same type and mode, in the order they were added. Lasers stay out, because they have rules of their own. */
function kindsOf(project: Project, lights: number[]): number[][] {
  const kinds = new Map<string, number[]>();
  for (const id of lights) {
    const fixture = fixtureOf(project, id);
    if (!fixture || fixture.limits) continue;
    const key = `${fixture.profileId}/${fixture.mode}`;
    kinds.set(key, [...(kinds.get(key) ?? []), id]);
  }
  return [...kinds.values()];
}

function build(project: Project, lights: number[], [name, start, length, more = {}]: Block, span: number, id: number, zoned: boolean): Effect | null {
  const preset = presetOf(name)!;
  if (preset.section === "colour" || preset.section === "position" ? !canShow(project, lights, preset.section) : !functionsOf(project, lights).has("dimmer")) return null;
  let effect = made(preset, { fixtures: lights, groups: [] }, zoned && more.over !== "lights");
  let { kind } = effect;
  if (kind.type === "colour" && more.colours) kind = withColours(kind, more.colours);
  if (more.round && !(kind.type === "curve" && kind.random)) kind = withLength(kind, beats(more.round), 120);
  if (kind.type === "curve" && more.high !== undefined) kind = { ...kind, curves: kind.curves.map((c) => ({ ...c, points: c.points.map((p) => ({ ...p, y: p.y * more.high! })) })) };
  if (kind.type === "position" && more.size) kind = { ...kind, path: { ...kind.path, size: kind.path.size.map((s) => s * more.size!) as [number, number] } };
  const { direction, repeat, mirror, offset, alternate } = more;
  const inside = effect.pattern.inside && more.over !== "stage" ? { ...effect.pattern.inside, ...(offset === undefined ? {} : { offset }), ...(alternate ? { alternate } : {}) } : undefined;
  effect = { ...effect, id, kind, pattern: { ...effect.pattern, inside, ...(direction ? { direction } : {}), ...(repeat ? { repeat } : {}), ...(mirror ? { mirror } : {}) } };
  return placed(effect, { start, length, fadeIn: more.fadeIn ?? 0, fadeOut: more.fadeOut ?? 0, from: more.from ?? 1, to: more.to ?? 1 }, span);
}

/** A whole show for these lights, in the order of the tracks. */
export function wholeFor(project: Project, lights: number[], { span, parts }: Whole): Effect[] {
  const effects: Effect[] = [];
  const kinds = kindsOf(project, lights).map((ids) => ({ ids, role: roleOf(project, ids[0]!) }));
  for (const { ids, role } of kinds) {
    for (const [roles, set, blocks] of parts) {
      const own = roles.includes(role) ? pickZones(project, ids, set) : [];
      if (!own.length) continue;
      for (const block of blocks) {
        const effect = build(project, own, block, span, nextId(effects), zonesOf(project, fixtureOf(project, ids[0]!)).length > 0);
        if (effect) effects.push(effect);
      }
    }
  }
  return effects;
}

const any = <T,>(list: readonly T[]): T => list[Math.floor(Math.random() * list.length)]!;

/** Another show every time, with the same few colors everywhere. */
export function surprise(project: Project, lights: number[], span: number): Effect[] {
  const colours = any([OCEAN, SUNSET, NEON, ICE, [[1, 0, 0], [1, 0.4, 0]], [[0, 1, 0.3], [0, 0.6, 1]]] satisfies Rgb[][]);
  const parts = kindsOf(project, lights).map((): Block[] => {
    const way: More = { direction: any(["right", "left", "out", "in", "around", "back", "diagonal"]), over: any([undefined, undefined, "stage"]), offset: any([0, 180, 360]), alternate: Math.random() < 0.3, mirror: Math.random() < 0.2 };
    const lengths = any([[span], [span / 2, span / 2], [span / 2, span / 4, span / 4]]);
    const dimmers = lengths.map((length, i): Block => [any(["comet", "wave", "chase", "burst", "fill", "bounce", "sparkle", "full"]), lengths.slice(0, i).reduce((a, b) => a + b, 0), length, { ...way, round: any([1, 2, 4]) }]);
    return [...dimmers, [any(["flow", "swap", "still", "liquid"]), 0, span, { ...way, colours, round: any([4, 8]) }], [any(["circles", "sweep", "fan", "nod", "eight"]), 0, span, { round: any([4, 8]) }]];
  });
  return kindsOf(project, lights).reduce<Effect[]>((all, ids, i) => {
    const show = wholeFor(project, ids, { id: "", name: "", about: "", span, parts: [[["heads", "strobes", "zoned", "plain"], "all", parts[i]!]] });
    return [...all, ...show.map((e, n) => ({ ...e, id: nextId(all) + n }))];
  }, []);
}
