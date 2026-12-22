/** A piece of a sentence. Bold text is something that stands on the screen, such as a button. */
export type Inline = { type: "text" | "label" | "key"; text: string } | { type: "link"; text: string; to: string };
export type Block =
  | { type: "heading" | "paragraph" | "note"; content: Inline[] }
  | { type: "steps" | "list"; items: Inline[][] };

const INLINE = /\*\*(.+?)\*\*|`(.+?)`|\[(.+?)\]\((.+?)\)/g;

export function inline(text: string): Inline[] {
  const parts: Inline[] = [];
  let at = 0;
  for (const match of text.matchAll(INLINE)) {
    if (match.index > at) parts.push({ type: "text", text: text.slice(at, match.index) });
    const [whole, label, key, link, to] = match;
    if (label) parts.push({ type: "label", text: label });
    else if (key) parts.push({ type: "key", text: key });
    else parts.push({ type: "link", text: link!, to: to! });
    at = match.index + whole.length;
  }
  if (at < text.length) parts.push({ type: "text", text: text.slice(at) });
  return parts;
}

const STARTS: [RegExp, "title" | "heading" | "note" | "steps" | "list"][] = [
  [/^# /, "title"], [/^## /, "heading"], [/^> ?/, "note"], [/^\d+\. /, "steps"], [/^- /, "list"],
];

/** Reads the small part of Markdown that the help pages use. Lines that belong together may be broken anywhere. */
export function parse(source: string): { title: string; blocks: Block[] } {
  let title = "";
  const blocks: Block[] = [];
  for (const part of source.trim().split(/\r?\n\s*\r?\n/)) {
    const lines: { type: (typeof STARTS)[number][1] | "paragraph"; text: string }[] = [];
    for (const line of part.split(/\r?\n/)) {
      const [start, type] = STARTS.find(([pattern]) => pattern.test(line)) ?? [];
      const last = lines.at(-1);
      if (!start || !type) {
        if (last) last.text += ` ${line.trim()}`;
        else lines.push({ type: "paragraph", text: line.trim() });
      } else if (type === "note" && last?.type === "note") last.text += ` ${line.replace(start, "")}`;
      else lines.push({ type, text: line.replace(start, "") });
    }
    lines.forEach(({ type, text }, i) => {
      const last = blocks.at(-1);
      if (type === "title") title = text;
      else if (type !== "steps" && type !== "list") blocks.push({ type, content: inline(text) });
      // An empty line ends a list, so the first line of a part always begins a new one.
      else if (i && last && "items" in last && last.type === type) last.items.push(inline(text));
      else blocks.push({ type, items: [inline(text)] });
    });
  }
  return { title, blocks };
}
