import type { AgentSetup } from "./types";

/** Flashes per second. The first is the usual advice for events with an audience. */
export const STROBE_LIMITS: [limit: number, name: string][] = [[4, "Gentle"], [8, "Medium"], [12, "Fast"], [15, "Fastest"]];

/** Most apps start the server themselves, from a file like this. */
export const appConfig = ({ program, args }: AgentSetup) => JSON.stringify({ mcpServers: { hertz: { command: program, args } } }, null, 2);

/** Versions 1 and 2 of Opencode both read this form. */
export const opencode = ({ program, args }: AgentSetup) =>
  JSON.stringify({ mcp: { hertz: { type: "local", command: [program, ...args] } } }, null, 2);

/** Over HTTP, because PowerShell takes away the "--" that a program would need. */
export const claudeCode = ({ settings: { port, key } }: AgentSetup) =>
  `claude mcp add --scope user --transport http hertz http://127.0.0.1:${port}/mcp --header "Authorization: Bearer ${key}"`;
