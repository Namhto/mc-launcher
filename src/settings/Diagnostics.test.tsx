import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Diagnostics } from "./Diagnostics";

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
});

/** A clipboard that takes a text, or does not. jsdom has none. */
function clipboard(writeText: (text: string) => Promise<void>) {
  const write = vi.fn(writeText);
  vi.stubGlobal("navigator", { clipboard: { writeText: write } });
  return write;
}

const press = () => fireEvent.click(screen.getByRole("button", { name: "Copy diagnostics" }));
const said = () => screen.getByRole("status").textContent;

test("the text of the core goes to the clipboard, and the screen says so", async () => {
  mockIPC((command) => (command === "diagnostics" ? "MC Launcher 1.2.3\nerrors" : null));
  const write = clipboard(() => Promise.resolve());
  render(<Diagnostics />);
  expect(said()).toBe("");

  press();

  await expect.poll(said).toBe("Copied. You can paste it now.");
  expect(write.mock.calls).toEqual([["MC Launcher 1.2.3\nerrors"]]);
});

test("a copy that fails is said, and the next one can work", async () => {
  mockIPC(() => "text");
  let works = false;
  clipboard(() => (works ? Promise.resolve() : Promise.reject(new Error("denied"))));
  render(<Diagnostics />);

  press();
  await expect.poll(said).toBe("It could not be copied. Try again.");

  works = true;
  press();
  expect(said()).toBe("");
  await expect.poll(said).toBe("Copied. You can paste it now.");
});

test("a second press while the first is not done does nothing", async () => {
  mockIPC(() => "text");
  const write = clipboard(() => Promise.resolve());
  render(<Diagnostics />);

  press();
  press();

  await expect.poll(said).toBe("Copied. You can paste it now.");
  expect(write).toHaveBeenCalledTimes(1);

  press();
  await expect.poll(() => write.mock.calls.length).toBe(2);
});

test("a core that does not answer is a copy that fails", async () => {
  mockIPC(() => {
    throw new Error("gone");
  });
  const write = clipboard(() => Promise.resolve());
  render(<Diagnostics />);

  press();

  await expect.poll(said).toBe("It could not be copied. Try again.");
  expect(write).not.toHaveBeenCalled();
});

test("an error of the core does not go to the clipboard", async () => {
  mockIPC(() => {
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- a refusal of the core is a plain object
    throw { code: "internal", message: "Something went wrong inside MC Launcher. Try again." };
  });
  const write = clipboard(() => Promise.resolve());
  render(<Diagnostics />);

  press();

  await expect.poll(said).toBe("It could not be copied. Try again.");
  expect(write).not.toHaveBeenCalled();
});
