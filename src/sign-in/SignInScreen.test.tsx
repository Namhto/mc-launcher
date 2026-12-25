import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import { App } from "../App";
import type { SignIn } from "../core/bindings";

const signedOut: SignIn = { type: "signedOut", problem: null };
let state: SignIn;
let asked: string[];
/** What a command answers in place of nothing. */
let refusal: object | undefined;

beforeEach(() => {
  state = signedOut;
  asked = [];
  refusal = undefined;
  window.history.replaceState(null, "", "#/sign-in");
  mockIPC(
    (command) => {
      if (command === "sign_in_state") return state;
      if (command === "tasks") return [];
      asked.push(command);
      // The core refuses with a plain object, which is what the bridge gives the UI.
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (refusal) throw refusal;
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => window.history.replaceState(null, "", "/"));

const now = (data: SignIn) => act(() => emit("core-event", { type: "signIn", data }));
const button = (name: string) => screen.getByRole("button", { name });
const press = async (name: string) => {
  await act(async () => {
    fireEvent.click(button(name));
    await Promise.resolve();
  });
};
const open = async () => {
  render(<App />);
  // The state has come once its event would be heard.
  await screen.findByRole("heading", { level: 1, name: "Sign in to play" });
  await act(() => new Promise((done) => setTimeout(done, 0)));
};

test("the sign-in has the window alone, with one button and a way out", async () => {
  await open();

  expect(screen.queryByRole("navigation")).toBeNull();
  expect(screen.getAllByRole("button").map((each) => each.textContent)).toEqual(["Sign in with Microsoft"]);
  screen.getByText(/^Not an official Minecraft product\./);
  screen.getByText(/Your password never reaches MC Launcher\./);
  expect(screen.getByRole("alert").textContent).toBe("");

  fireEvent.click(screen.getByRole("link", { name: "Not now" }));

  await screen.findByRole("heading", { level: 1, name: "Instances" });
  screen.getByRole("link", { name: "Account Not signed in" });
});

test("while the browser is open, the page can be opened again and the wait can be cancelled", async () => {
  await open();
  await press("Sign in with Microsoft");
  await now({ type: "inBrowser" });

  expect(screen.getByRole("status").textContent).toMatch(/^Waiting for your browser/);
  // A second press starts nothing, and the button keeps its place.
  expect(button("Sign in with Microsoft").getAttribute("aria-disabled")).toBe("true");
  await press("Sign in with Microsoft");
  await press("Open the page again");
  button("Cancel").focus();
  await press("Cancel");

  expect(asked).toEqual(["start_sign_in", "open_sign_in_page", "cancel_sign_in"]);
  expect(document.activeElement).toBe(button("Sign in with Microsoft"));
});

test("how a sign-in ended is said, and is gone with the next one", async () => {
  await open();
  const message = "The sign-in was cancelled. You can start it again at any time.";

  await now({ type: "signedOut", problem: { code: "cancelled", message } });
  expect(screen.getByRole("alert").textContent).toBe(message);
  expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  expect(button("Sign in with Microsoft").getAttribute("aria-disabled")).toBe("false");

  await now({ type: "inBrowser" });
  expect(screen.getByRole("alert").textContent).toBe("");
});

test("a press that does not work says why", async () => {
  refusal = { code: "unavailable", message: "MC Launcher could not open your browser." };
  await open();

  await press("Sign in with Microsoft");

  expect(screen.getByRole("alert").textContent).toBe("MC Launcher could not open your browser.");
});

test("after the browser the launcher finishes, and the way goes on to the instances", async () => {
  await open();

  await now({ type: "finishing" });
  expect(screen.getByRole("status").textContent).toMatch(/^Signing you in/);
  expect(screen.queryByRole("button", { name: "Open the page again" })).toBeNull();
  button("Cancel");

  await now({ type: "signedIn" });
  expect(screen.queryByRole("button")).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: "Go to your instances" }));

  const account = await screen.findByRole("link", { name: "Account Signed in" });
  expect(account.getAttribute("href")).toBe("#/account");
});

test("a sign-in that began before the screen was there is shown", async () => {
  state = { type: "inBrowser" };

  await open();

  screen.getByText("Waiting for your browser");
});
