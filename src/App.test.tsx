import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { App } from "./App";

test("the window holds one named, empty main area", () => {
  render(<App />);

  const main = screen.getByRole("main", { name: "MC Launcher" });
  expect(main.childElementCount).toBe(0);
});
