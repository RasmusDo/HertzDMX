import { expect, test } from "vitest";
import { appConfig, claudeCode, opencode } from "./agents";

const setup = {
  settings: { on: true, port: 47310, key: "abc", strobeLimit: 4 },
  program: "C:\\Program Files\\Hertz\\hertz-desktop.exe", args: ["--mcp", "C:\\Users\\Me\\agents.json"],
};

test("Windows paths survive in the settings of an app", () => {
  expect(JSON.parse(appConfig(setup)).mcpServers.hertz).toEqual({ command: setup.program, args: setup.args });
});

test("Opencode gets the program and its arguments in one list", () => {
  expect(JSON.parse(opencode(setup))).toEqual({ mcp: { hertz: { type: "local", command: [setup.program, ...setup.args] } } });
});

test("Claude Code gets the address and the key", () => {
  expect(claudeCode(setup)).toContain('http://127.0.0.1:47310/mcp --header "Authorization: Bearer abc"');
});
