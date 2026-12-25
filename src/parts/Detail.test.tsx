import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Detail } from "./Detail";

const COPIED = "Copied. You can paste it now.";
const said = () => screen.getAllByRole("status").map((line) => line.textContent);

function clipboard() {
  const writeText = vi.fn(() => Promise.resolve());
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  return writeText;
}

afterEach(() => vi.unstubAllGlobals());

test("a technical value has a plain name and can be copied", async () => {
  const writeText = clipboard();
  render(<Detail name="Folder" value="C:\Games\instances\fabric" />);

  screen.getByText("Folder");
  screen.getByText("C:\\Games\\instances\\fabric");
  fireEvent.click(screen.getByRole("button", { name: "Copy: Folder" }));

  await expect.poll(said).toEqual([COPIED]);
  expect(writeText.mock.calls).toEqual([["C:\\Games\\instances\\fabric"]]);
});

test("only the value that was copied last says so", async () => {
  clipboard();
  render(
    <>
      <Detail name="Folder" value="one" />
      <Detail name="Player ID" value="two" />
    </>,
  );

  fireEvent.click(screen.getByRole("button", { name: "Copy: Folder" }));
  await expect.poll(said).toEqual([COPIED, ""]);
  fireEvent.click(screen.getByRole("button", { name: "Copy: Player ID" }));
  await expect.poll(said).toEqual(["", COPIED]);
});

test("without a value there is no row", () => {
  render(<Detail name="Folder" value="" />);

  expect(screen.queryByText("Folder")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
});
