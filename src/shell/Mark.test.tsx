import { render } from "@testing-library/react";
import { expect, it } from "vitest";
import icon from "../../src-tauri/icons/icon.svg?raw";
import { Mark } from "./Mark";

function drawingOf(svg: Element) {
  return {
    grid: svg.getAttribute("viewBox"),
    edges: svg.getAttribute("shape-rendering"),
    shapes: [...svg.children].map((shape) => [
      shape.tagName,
      shape.getAttribute("d") ?? [shape.getAttribute("width"), shape.getAttribute("height")],
    ]),
  };
}

it("has the same drawing as the icon of the app", () => {
  const { container } = render(<Mark size={24} />);
  const own = new DOMParser().parseFromString(icon, "image/svg+xml").documentElement;
  expect(drawingOf(own).shapes).toHaveLength(2);
  expect(drawingOf(container.querySelector("svg")!)).toEqual(drawingOf(own));
});
