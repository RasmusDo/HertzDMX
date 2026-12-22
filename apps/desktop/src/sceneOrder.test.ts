import { expect, test } from "vitest";
import { arrange, type Folder, moveFolder, moveScene, newFolderName, renameFolder, sceneFolders } from "./sceneOrder";

type Item = { id: number; folder: string };
const folders = sceneFolders([{ id: 1, folder: "Looks" }, { id: 2, folder: "Colors" }, { id: 3, folder: "" }, { id: 4, folder: "Looks" }]);
const ids = (of: Folder<Item>[]) => of.map(([name, inside]) => [name, inside.map((s) => s.id)]);

test("folders stand in the order of their scenes, after what is in none", () => {
  expect(ids(folders)).toEqual([["", [3]], ["Looks", [1, 4]], ["Colors", [2]]]);
});

test("a scene moves within its folder, to another one and to a new one", () => {
  expect(ids(moveScene(folders, 4, "Looks", 1))).toEqual([["", [3]], ["Looks", [4, 1]], ["Colors", [2]]]);
  expect(ids(moveScene(folders, 1, "Colors", null))).toEqual([["", [3]], ["Looks", [4]], ["Colors", [2, 1]]]);
  expect(ids(moveScene(folders, 1, "Intro", null)).at(-1)).toEqual(["Intro", [1]]);
  expect(ids(moveScene(folders, 1, "Looks", 1))).toEqual(ids(folders));
});

test("folders swap places, but scenes in no folder stay first", () => {
  expect(ids(moveFolder(folders, "Colors", -1))).toEqual([["", [3]], ["Colors", [2]], ["Looks", [1, 4]]]);
  expect(moveFolder(folders, "Looks", -1)).toBe(folders);
  expect(moveFolder(folders, "Colors", 1)).toBe(folders);
});

test("a folder that gets the name of another one joins it", () => {
  expect(ids(renameFolder(folders, "Colors", "Washes"))).toEqual([["", [3]], ["Looks", [1, 4]], ["Washes", [2]]]);
  expect(ids(renameFolder(folders, "Colors", "Looks"))).toEqual([["", [3]], ["Looks", [1, 4, 2]]]);
});

test("new folders get a free name", () => {
  expect(newFolderName(folders)).toBe("New folder");
  expect(newFolderName([["New folder", []]])).toBe("New folder 2");
});

test("only a real change is sent, and it says where every scene goes", () => {
  expect(arrange(folders, moveScene(folders, 1, "Looks", 4))).toBeNull();
  expect(arrange(folders, moveScene(folders, 2, "", null))).toEqual({
    type: "arrangeScenes",
    scenes: [{ scene: 3, folder: "" }, { scene: 2, folder: "" }, { scene: 1, folder: "Looks" }, { scene: 4, folder: "Looks" }],
  });
});
