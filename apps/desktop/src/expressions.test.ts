import { expect, test } from "vitest";
import { evaluate } from "./expressions";

const bytes = (text: string, ...values: number[]) =>
  evaluate(text, values.map((value) => ({ value: value / 255, degrees: [-270, 270] as [number, number] })))?.map((v) => Math.round(v * 255));

test("plain values, units and sums", () => {
  expect(bytes("128", 0, 5)).toEqual([128, 128]);
  expect(bytes("50%", 0)).toEqual([128]);
  expect(bytes("0°", 9)).toEqual([128]);
  expect(bytes("-270deg", 9)).toEqual([0]);
  expect(bytes("255/2", 0)).toEqual([128]);
  expect(bytes("12,5%", 0)).toEqual([32]);
  expect(bytes("300", 0)).toEqual([255]);
});

test("changes start from what each light has", () => {
  expect(bytes("+10", 0, 100, 250)).toEqual([10, 110, 255]);
  expect(bytes("-10", 0, 100)).toEqual([0, 90]);
  expect(bytes("*2", 20, 30)).toEqual([40, 60]);
  expect(bytes("+54°", 0)).toEqual([26]);
});

test("ranges spread over the lights", () => {
  expect(bytes("0 to 200", 9, 9, 9)).toEqual([0, 100, 200]);
  expect(bytes("0-200", 9, 9, 9)).toEqual([0, 100, 200]);
  expect(bytes("0..100%..0", 9, 9, 9, 9, 9)).toEqual([0, 128, 255, 128, 0]);
  expect(bytes("10 thru 20", 9)).toEqual([10]);
});

test("nonsense changes nothing", () => {
  for (const text of ["", "red", "10 to", "5/0", "--5", "+"]) expect(bytes(text, 7)).toBeUndefined();
  expect(evaluate("90°", [{ value: 0 }])).toBeNull();
});
