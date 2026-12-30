import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "../App";
import type { CoreError, SignIn } from "../core/bindings";

const signedIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null } satisfies SignIn;
const signedOut: SignIn = { type: "signedOut", problem: null, failed: null };
let asked: string[];
/** What a command answers, or how it fails. */
let answers: Record<string, () => unknown>;
let copied: string[];

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  asked = [];
  copied = [];
  answers = { sign_in_state: () => signedIn, player_id: () => "0a1b2c3d-0000-4000-8000-000000000001", tasks: () => [], running_games: () => [], settings: () => ({ settings: { whenGameStarts: "keepOpen", java: {} }, problem: null }) };
  window.history.replaceState(null, "", "#/account");
  mockIPC(
    (command) => {
      asked.push(command);
      return answers[command]?.() ?? null;
    },
    { shouldMockEvents: true },
  );
  vi.stubGlobal("navigator", { clipboard: { writeText: (text: string) => Promise.resolve(void copied.push(text)) } });
});
afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

const main = () => within(screen.getByRole("main"));
const now = (data: SignIn) => act(() => emit("core-event", { type: "signIn", data }));
const press = (name: string) =>
  act(async () => {
    fireEvent.click(main().getByRole("button", { name }));
    await Promise.resolve();
  });
const problem = () => main().getByRole("alert").textContent;
const because = (code: CoreError["code"], message: string): SignIn => ({ ...signedIn, problem: { code, message } });
async function open() {
  render(<App />);
  await screen.findByRole("button", { name: "Sign out" });
}

test("the screen says who is signed in, and shows no ID", async () => {
  await open();

  expect(main().getByRole("heading", { level: 1 }).textContent).toBe("Account");
  main().getByText("PixelMarten");
  expect(main().getByText("PixelMarten").closest(".row")!.querySelectorAll("rect")).toHaveLength(0);
  const face = Array.from({ length: 64 }, () => "#c99a72");
  await now({ ...signedIn, player: { ...signedIn.player, face } });
  expect(main().getByText("PixelMarten").closest(".row")!.querySelectorAll("rect")).toHaveLength(64);
  main().getByText("Your instances and worlds stay on this computer when you sign out.");
  main().getByText("This account owns Minecraft: Java Edition. The session renews by itself.");
  expect(problem()).toBe("");
  expect(main().getAllByRole("button").map((button) => button.textContent)).toEqual(["Sign out", "Refresh profile", "Copy player ID"]);
  expect(asked).not.toContain("player_id");
  screen.getByRole("link", { name: "PixelMarten Microsoft account", current: "page" });
});

test("the player ID goes to the clipboard and not onto the screen", async () => {
  await open();
  await press("Copy player ID");

  await main().findByText("Copied. You can paste it now.");
  expect(copied).toEqual(["0a1b2c3d-0000-4000-8000-000000000001"]);
  expect(document.body.textContent).not.toContain("0a1b2c3d");

  answers.player_id = () => null;
  await press("Copy player ID");
  await main().findByText("It could not be copied. Try again.");
});

test("what is wrong with the account is said above, and nothing tells the player to sign out", async () => {
  await open();

  await now(because("account", "This account belongs to a child."));
  expect(problem()).toBe("This account belongs to a child.");
  main().getByText("You do not have to sign out: once that is put right, MC Launcher renews your session by itself.");

  // Nobody has to do anything about this one, so it is said without a fuss.
  await now(because("notRenewed", "Your session was not renewed."));
  expect(problem()).toBe("");
  main().getByText("This account owns Minecraft: Java Edition. Your session was not renewed.");

  await now(because("storage", "Windows did not keep your sign-in."));
  expect(problem()).toBe("Windows did not keep your sign-in.");
});

test("Refresh profile asks once at a time and says what came of it", async () => {
  let done: (answer: null) => void = () => undefined;
  answers.refresh_profile = () => new Promise((resolve) => (done = resolve));
  await open();
  const times = () => asked.filter((command) => command === "refresh_profile").length;

  await press("Refresh profile");
  main().getByText("Refreshing");
  await press("Refresh profile");
  expect(times()).toBe(1);
  done(null);
  await main().findByText("Up to date");

  answers.refresh_profile = () => fail({ code: "notRenewed", message: "Your session was not renewed." });
  await press("Refresh profile");
  await main().findByText("Not refreshed");
  expect(times()).toBe(2);

  // A launch has renewed the session since, and another one has not.
  await now(because("notRenewed", "Your session was not renewed."));
  main().getByText("Not refreshed");
  await now(signedIn);
  expect(main().queryByText("Not refreshed")).toBeNull();
  answers.refresh_profile = () => null;
  await press("Refresh profile");
  await main().findByText("Up to date");
  await now(because("notRenewed", "Your session was not renewed."));
  expect(main().queryByText("Up to date")).toBeNull();

  // Even a mistake in the program ends it.
  answers.refresh_profile = () => fail(new Error("broken"));
  await press("Refresh profile");
  await main().findByText("Not refreshed");
});

test("after a sign-out the sign-in takes the place of the screen", async () => {
  answers.sign_out = () => fail({ code: "storage", message: "You are still signed in." });
  await open();
  await press("Sign out");
  await vi.waitFor(() => expect(problem()).toBe("You are still signed in."));

  answers.sign_out = () => null;
  await press("Sign out");
  expect(problem()).toBe("");
  const before = window.history.length;
  await now(signedOut);

  const title = await screen.findByRole("heading", { level: 1, name: "Sign in to play" });
  // It has taken the place of the screen, so Back does not lead to it.
  expect(window.history.length).toBe(before);
  await vi.waitFor(() => expect(document.activeElement).toBe(title));
});

test("while a sign-in goes on it takes the place of the screen as well", async () => {
  answers.sign_in_state = () => ({ type: "finishing" });
  render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Sign in to play" });
});

test("a session that ends by itself leads to the sign-in, which says why", async () => {
  await open();
  await now({ type: "signedOut", problem: { code: "signInOver", message: "Microsoft wants to see you again." }, failed: null });

  await screen.findByRole("heading", { level: 1, name: "Sign in to play" });
  screen.getByText("Microsoft wants to see you again.");
});
