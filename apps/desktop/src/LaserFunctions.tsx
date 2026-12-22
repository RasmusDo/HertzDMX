import { Move, ShieldAlert } from "lucide-react";
import { type ReactNode, useState } from "react";
import { type Category, choiceAt, isOff, middle } from "./attributes";
import { evaluate } from "./expressions";
import { Card, Fader, PositionPad } from "./faders";
import { LOOKS, type Part } from "./Functions";
import { allowedSpan, laserCategory, laserLabel, patternOf, type PatternId, type Span, within } from "./laser";
import { LaserSwitch } from "./LaserSwitch";
import { newGesture, send, showError, useApp } from "./store";
import type { Attribute, Fixture, Range, Values } from "./types";
import { showPanel } from "./workspace";

/** The limits are below everything else that can be set on a light. */
function showLimits() {
  showPanel("properties");
  window.setTimeout(() => document.querySelector(".laser-limits")?.scrollIntoView(), 100);
}

const ORDER: Category[] = ["Dimmer", "Color", "Position", "Beam", "Other"];

/**
 * The controls of lasers. One channel often holds a position and a movement that takes over from it,
 * so both are on one card, and whatever was touched last wins.
 */
export function LaserFunctions({ lasers, parts, category }: { lasers: Fixture[]; parts: Map<Attribute, Part>; category: "All" | Category }) {
  const [picked, setPattern] = useState<PatternId>("A");
  const all = [...parts.values()];
  const two = parts.has("pan2") || parts.has("zoom2");
  const pattern = two ? picked : "A";
  const ids = lasers.map((l) => l.id);
  const locked = lasers.some((l) => !l.limits!.programs);

  const change = (values: Values, gesture = newGesture()) => send({ type: "setValues", fixtures: ids, values, gesture });
  const movementOf = (attribute: Attribute) => all.find((p) => p.control.sharesWith === attribute);
  /** A movement ignores the position, so setting a position ends it. */
  const still = (...attributes: Attribute[]): Values => Object.fromEntries(attributes.flatMap((a) => movementOf(a)?.control.attribute ?? []).map((a) => [a, 0]));
  const first = ({ lights, control }: Part) => lights[0]?.value ?? control.default;
  /** The choice that all of them have, or -1. */
  const chosenIn = ({ control, lights }: Part) => {
    const places = new Set(lights.map((l) => choiceAt(control.choices, l.value)));
    return places.size === 1 ? [...places][0]! : -1;
  };

  const fader = (part: Part, label: string) => {
    const { attribute } = part.control;
    const allowed = allowedSpan(attribute, lasers);
    const values = part.lights.map((l) => l.value);
    if (allowed[0] === allowed[1]) {
      return (
        <div className="locked">
          <p>Locked in the middle until you choose which end is larger.</p>
          <button onClick={showLimits}>Open laser limits</button>
        </div>
      );
    }
    return (
      <Fader key={`${attribute}/${ids.join()}`} label={label} value={values[0] ?? 0} mixed={values.some((v) => v !== values[0])} allowed={allowed}
        onChange={(value, gesture) => change({ [attribute]: value, ...still(attribute) }, gesture)}
        onType={(text) => {
          const typed = evaluate(text, part.lights);
          if (!typed) return showError(`"${text}" is not a value. Type a number such as 128, 50% or +10, or a range such as 0 to 255.`);
          send({ type: "setEach", values: part.lights.map(({ id }, i) => [id, { [attribute]: within(allowed, typed[i]!), ...still(attribute) }]), gesture: newGesture() });
        }} />
    );
  };

  /** What a range of a channel leaves to set, such as the speed of a movement. */
  const amount = (attribute: Attribute, label: string, { from, to }: Range, value: number) => {
    if (to - from < 8) return null;
    const [low, size] = [from / 255, (to - from) / 255];
    const at = (part: number) => low + within([0, 1], part) * size;
    return (
      <Fader key={`${attribute}/${from}/${ids.join()}`} label={`${label} amount`} value={(value - low) / size} mixed={false}
        onChange={(part, gesture) => change({ [attribute]: at(part) }, gesture)}
        onType={(text) => {
          const typed = evaluate(text, [{ value: (value - low) / size }]);
          if (!typed) return showError(`"${text}" is not a value. Type a number such as 128, 50% or +10.`);
          change({ [attribute]: at(typed[0]!) });
        }} />
    );
  };

  const choices = (part: Part, label: string, off?: string) => {
    const { attribute, choices } = part.control;
    return (
      <select className="choices" size={2} aria-label={`${label} choice`} value={chosenIn(part)}
        onChange={(e) => {
          const range = choices[Number(e.target.value)];
          if (range) change({ [attribute]: middle(range) });
        }}>
        {choices.map((range, i) => {
          const name = off && range.to === 0 ? off : range.label;
          return <option key={i} value={i} disabled={locked && range.moves}>{name}</option>;
        })}
      </select>
    );
  };

  function renderCard(part: Part): ReactNode {
    const { control } = part;
    const { attribute } = control;
    const label = laserLabel(control);
    const [icon, tint] = LOOKS[laserCategory(control)];
    const movement = movementOf(attribute);
    const moves = movement ? chosenIn(movement) : 0;
    const chosen = chosenIn(part);
    let content;
    if (movement) {
      content = (
        <>
          {moves > 0 ? amount(movement.control.attribute, label, movement.control.choices[moves]!, first(movement)) : fader(part, label)}
          {choices(movement, label, "Not moving")}
        </>
      );
    } else if (control.choices.length > 1) {
      // The numbers between two choices mean something else, so there is only a fader for the part that was chosen.
      content = (
        <>
          {chosen >= 0 && !control.choices.some(isOff) && amount(attribute, label, control.choices[chosen]!, first(part))}
          {choices(part, label)}
        </>
      );
    } else {
      content = fader(part, label);
    }
    return <Card key={attribute} label={label} icon={icon} tint={tint} touched={part.touched || !!movement?.touched}>{content}</Card>;
  }

  const [across, up] = (pattern === "B" ? ["pan2", "tilt2"] : ["pan", "tilt"]) as [Attribute, Attribute];
  const [pan, tilt] = [parts.get(across), parts.get(up)];
  const area: { pan: Span; tilt: Span } = { pan: allowedSpan(across, lasers), tilt: allowedSpan(up, lasers) };
  const shown = all.filter(({ control }) => !(control.sharesWith && parts.has(control.sharesWith)) && (patternOf(control) ?? pattern) === pattern);
  const section = (c: Category) => (category === "All" || category === c) && (
    <>
      {c === "Position" && pan && tilt && (
        <Card key="pad" label="Position" icon={Move} tint="#2c8a4b" touched={pan.touched || tilt.touched}>
          <PositionPad pan={first(pan)} tilt={first(tilt)} area={area}
            onChange={(at, gesture) => change({ [across]: at.pan, [up]: at.tilt, ...still(across, up) }, gesture)} />
        </Card>
      )}
      {shown.filter((p) => laserCategory(p.control) === c).map(renderCard)}
    </>
  );

  return (
    <div className="laser-functions">
      <div className="laser-state">
        <State lasers={ids} parts={all} />
        <span className="space" />
        {locked && all.some((p) => p.control.choices.some((r) => r.moves)) && (
          <button title="Allow automatic movement and programs in the laser limits" onClick={showLimits}><ShieldAlert size={14} />Movement locked</button>
        )}
        {two && (
          <span className="segments" role="group" aria-label="Pattern to change">
            {(["A", "B"] as const).map((id) => <button key={id} aria-pressed={pattern === id} onClick={() => setPattern(id)}>Pattern {id}</button>)}
          </span>
        )}
      </div>
      <div className="cards">{ORDER.map((c) => <div className="card-group" key={c}>{section(c)}</div>)}</div>
    </div>
  );
}

/** Says why there is no light, because every other control seems to do nothing then. */
function State({ lasers, parts }: { lasers: number[]; parts: Part[] }) {
  const on = useApp((s) => s.show?.lasers ?? false);
  const cut = useApp((s) => !!s.show && (s.show.blackout || s.show.grandMaster === 0));
  const dark = useApp((s) => lasers.every((id) => !s.live?.fixtures.find((f) => f.id === id)?.intensity));
  const switches = parts.find((p) => p.control.choices.some(isOff))?.control;
  if (!on) return <><p>Lasers are off. Hold to turn them on:</p><LaserSwitch className="" size={14} /></>;
  if (cut) return <p>Blackout or the grand master at 0 keeps the lasers off.</p>;
  if (dark && switches) return <p>No light yet. Choose what the laser does under {switches.label}.</p>;
  return <p className="quiet">Lasers can give light.</p>;
}
