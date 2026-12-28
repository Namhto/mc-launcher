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
  expect(screen.getByTitle("C:\\Games\\instances\\fabric").textContent).toBe("C:\\Games\\instances\\fabric");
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

test("a copy that takes long and ends last is the one that says so", async () => {
  const waiting: (() => void)[] = [];
  const writeText = vi.fn(() => new Promise<void>((done) => waiting.push(done)));
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  render(
    <>
      <Detail name="Folder" value="one" />
      <Detail name="Player ID" value="two" />
    </>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Copy: Folder" }));
  fireEvent.click(screen.getByRole("button", { name: "Copy: Player ID" }));
  await expect.poll(() => waiting.length).toBe(2);

  waiting[1]!();
  await expect.poll(said).toEqual(["", COPIED]);
  waiting[0]!();
  await expect.poll(said).toEqual([COPIED, ""]);
});

test("a failed copy leaves the line of the one before, and the next copy takes both away", async () => {
  const FAILED = "It could not be copied. Try again.";
  const writeText = vi.fn((text: string) => (text === "two" ? Promise.reject(new Error("no")) : Promise.resolve()));
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  render(
    <>
      <Detail name="Folder" value="one" />
      <Detail name="Player ID" value="two" />
      <Detail name="Build" value="three" />
    </>,
  );

  fireEvent.click(screen.getByRole("button", { name: "Copy: Folder" }));
  await expect.poll(said).toEqual([COPIED, "", ""]);
  fireEvent.click(screen.getByRole("button", { name: "Copy: Player ID" }));
  await expect.poll(said).toEqual([COPIED, FAILED, ""]);
  fireEvent.click(screen.getByRole("button", { name: "Copy: Build" }));
  await expect.poll(said).toEqual(["", "", COPIED]);
});

test("another value has not been copied", async () => {
  clipboard();
  const { rerender } = render(<Detail name="Folder" value="one" />);
  fireEvent.click(screen.getByRole("button", { name: "Copy: Folder" }));
  await expect.poll(said).toEqual([COPIED]);

  rerender(<Detail name="Folder" value="two" />);

  expect(said()).toEqual([""]);
});

test("without a value there is no row", () => {
  render(<Detail name="Folder" value="" />);

  expect(screen.queryByText("Folder")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
});

test("the end of a path is a part of its own, and a value that is none stays whole", () => {
  render(
    <>
      <Detail name="Folder" value="C:\Games\instances\fabric" />
      <Detail name="Build" value="fabric-loader" />
    </>,
  );

  const parts = (title: string) => [...screen.getByTitle(title).children].map((part) => part.textContent);
  expect(parts("C:\\Games\\instances\\fabric")).toEqual(["C:\\Games\\instances", "\\fabric"]);
  expect(parts("fabric-loader")).toEqual(["", "fabric-loader"]);
});
