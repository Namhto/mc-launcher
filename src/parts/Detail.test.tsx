import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Detail } from "./Detail";

afterEach(() => vi.unstubAllGlobals());

test("a technical value has a plain name and can be copied", async () => {
  const writeText = vi.fn(() => Promise.resolve());
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  render(<Detail name="Folder" value="C:\Games\instances\fabric" />);

  screen.getByText("Folder");
  screen.getByText("C:\\Games\\instances\\fabric");
  fireEvent.click(screen.getByRole("button", { name: "Copy Folder" }));

  await expect.poll(() => screen.getByRole("status").textContent).toBe("Copied. You can paste it now.");
  expect(writeText.mock.calls).toEqual([["C:\\Games\\instances\\fabric"]]);
});
