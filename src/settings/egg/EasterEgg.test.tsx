import { cleanup, render } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import tokens from "../../tokens.css?raw";
import { EasterEgg, PICTURES } from "./EasterEgg";
import { GRID, paths, ROLES } from "./picture";

const LAYERS = ["always", "dark", "light"] as const;
const drawings = PICTURES.flatMap((picture) => LAYERS.flatMap((layer) => picture[layer] ?? []));

test("every picture fits its grid, and every letter in it has a role that is used", () => {
  expect(PICTURES).toHaveLength(4);
  const used = new Set<string>();
  for (const drawing of drawings) {
    const lines = drawing.split("\n").slice(1);
    expect(lines.length).toBeLessThanOrEqual(GRID.height + 1);
    for (const line of lines) {
      expect(line.length).toBeLessThanOrEqual(GRID.width);
      for (const letter of line.replaceAll(".", "")) used.add(letter);
    }
  }
  expect([...used].sort()).toEqual(Object.keys(ROLES).sort());
  // Both themes show something of every picture.
  expect(PICTURES.filter(({ always, dark, light }) => !(always ?? dark) || !(always ?? light))).toEqual([]);
});

test("every role has a colour in both themes, or none on purpose", () => {
  const [dark, light] = tokens.split(':root[data-theme="light"]').map(
    (block) => new Map([...block.matchAll(/--egg-([\w-]+): (#[0-9a-f]{6}|none);/g)].map(([, role, colour]) => [role!, colour!])),
  );
  const roles = Object.values(ROLES).sort();
  expect([...dark!.keys()].sort()).toEqual(roles);
  expect([...light!.keys()].sort()).toEqual(roles);

  // A square is never drawn without a colour.
  const drawn = (layers: readonly (typeof LAYERS)[number][]) =>
    PICTURES.flatMap((picture) => layers.flatMap((layer) => paths(picture[layer] ?? "").map(([role]) => role)));
  expect(drawn(["always", "dark"]).filter((role) => dark!.get(role) === "none")).toEqual([]);
  expect(drawn(["always", "light"]).filter((role) => light!.get(role) === "none")).toEqual([]);
});

test("a drawing becomes one path for each role", () => {
  expect(paths("\nbb.b\n\n.a\n")).toEqual([
    ["wood", "M0 0h2v1h-2zM3 0h1v1h-1z"],
    ["skin", "M1 2h1v1h-1z"],
  ]);
});

test("another picture comes each time, and the same one stays", () => {
  // The same draw each time, so that only the rule makes them differ.
  const draw = vi.spyOn(Math, "random");
  const shown = () => document.querySelector("svg")!.innerHTML;
  for (const number of [0, 0.5, 0.999]) {
    draw.mockReturnValue(number);
    let last = "";
    for (let open = 0; open < 6; open++) {
      const { rerender } = render(<EasterEgg />);
      const picture = shown();
      expect(picture).not.toBe(last);
      rerender(<EasterEgg />);
      expect(shown()).toBe(picture);
      last = picture;
      cleanup();
    }
  }
  draw.mockRestore();
});

test("only the eye finds it", () => {
  render(<EasterEgg />);

  expect(document.querySelector(".egg")!.getAttribute("aria-hidden")).toBe("true");
  expect(document.querySelector(".egg")!.textContent).toBe("You don't need all this space");
  expect(document.querySelectorAll(".egg :is(a, button, [tabindex])")).toHaveLength(0);
});
