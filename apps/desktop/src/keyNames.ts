type Layout = { get(code: string): string | undefined };

/** What is printed on the keys of this keyboard. Windows can tell. Elsewhere the names are those of a US keyboard. */
let layout: Layout | undefined;
(globalThis.navigator as { keyboard?: { getLayoutMap?(): Promise<Layout> } } | undefined)?.keyboard?.getLayoutMap?.().then((map) => { layout = map; }, () => {});

/** The name of a `KeyboardEvent.code`: "KeyQ" becomes "Q", and "ArrowUp" becomes "Arrow Up". */
export const keyName = (code: string) => layout?.get(code)?.toUpperCase() ?? code.replace(/^(Key|Digit)/, "").replace(/([a-z])([A-Z0-9])/g, "$1 $2");
