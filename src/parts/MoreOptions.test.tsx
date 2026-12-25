import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { MoreOptions } from "./MoreOptions";

const section = () => screen.getByRole<HTMLDetailsElement>("group");
const summary = () => section().querySelector("summary")!;

test("the section is closed, and says its name and what it holds", () => {
  render(<MoreOptions hint="Fabric Loader 0.20.1 · 4 GB memory">inside</MoreOptions>);

  expect(section().open).toBe(false);
  expect(summary().textContent.trim()).toBe("More options Fabric Loader 0.20.1 · 4 GB memory");
  expect(summary().contains(screen.getByText("inside"))).toBe(false);
});

test("a press on it opens it, and it stays open when what it shows changes", () => {
  const { rerender } = render(<MoreOptions hint="4 GB memory">inside</MoreOptions>);

  fireEvent.click(summary());
  rerender(
    <MoreOptions hint="6 GB memory" changed>
      inside
    </MoreOptions>,
  );

  expect(section().open).toBe(true);
  expect(summary().textContent).toBe("More options 6 GB memory Changed");
});

test("the closed section says Changed only while a value inside differs from its default", () => {
  const { rerender } = render(
    <MoreOptions hint="6 GB memory" changed>
      inside
    </MoreOptions>,
  );
  expect(section().open).toBe(false);
  expect(summary().contains(screen.getByText("Changed"))).toBe(true);

  rerender(<MoreOptions hint="4 GB memory">inside</MoreOptions>);
  expect(screen.queryByText("Changed")).toBeNull();
});
