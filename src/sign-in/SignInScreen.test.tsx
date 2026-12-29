import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "../App";
import type { SignIn } from "../core/bindings";

const signedOut: SignIn = { type: "signedOut", problem: null, failed: null };
const face = Array.from({ length: 64 }, (_, at) => (at === 9 ? "#ff0000" : "#c99a72"));
const signedIn = { type: "signedIn", player: { name: "PixelMarten", face }, problem: null } satisfies SignIn;
let state: SignIn;
let asked: string[];
/** Holds up the answer to "how far is it". */
let hold: Promise<void> | undefined;
/** What a command answers in place of nothing. */
let refusal: object | undefined;
/** The core cannot say how far the sign-in is. */
let isBroken: object | undefined;

beforeEach(() => {
  state = signedOut;
  asked = [];
  refusal = undefined;
  isBroken = undefined;
  hold = undefined;
  window.history.replaceState(null, "", "#/sign-in");
  mockIPC(
    async (command) => {
      if (command === "sign_in_state") {
        // eslint-disable-next-line @typescript-eslint/only-throw-error
        if (isBroken) throw isBroken;
        const answer = state;
        await hold;
        return answer;
      }
      if (command === "tasks" || command === "running_games") return [];
      if (command === "settings") return { settings: { whenGameStarts: "keepOpen", java: {} }, problem: null };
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
/** What the card says about how far the sign-in is. */
const card = () => screen.getAllByRole("status")[1]!.textContent;
/** Leaves the sign-in for Instances. */
const leave = async () => {
  fireEvent.click(screen.getByRole("link", { name: "Instances" }));
  await screen.findByRole("heading", { level: 1, name: "Instances" });
};
const open = async () => {
  render(<App />);
  // The state has come once its event would be heard.
  await screen.findByRole("heading", { level: 1, name: "Sign in to play" });
  await act(() => new Promise((done) => setTimeout(done, 0)));
};

test("the sidebar does not call anybody signed out before the core has said it", async () => {
  window.history.replaceState(null, "", "#/instances");
  state = signedIn;
  let answer = () => {};
  hold = new Promise((done) => (answer = done));
  render(<App />);
  await act(() => new Promise((done) => setTimeout(done, 0)));

  expect(screen.getByRole("link", { name: /^Account/ }).textContent).toBe("Account \u00a0");

  await act(async () => {
    answer();
    await hold;
  });
  await screen.findByRole("link", { name: "PixelMarten Microsoft account" });
});

test("the sidebar says when a player who was signed in has to do it again, and leads there", async () => {
  window.history.replaceState(null, "", "#/instances");
  state = { type: "signedOut", problem: { code: "signInOver", message: "Microsoft wants to see you." }, failed: null };
  render(<App />);

  fireEvent.click(await screen.findByRole("link", { name: "Account Sign in again" }));

  await screen.findByRole("button", { name: "Sign in with Microsoft" });
  expect(screen.getByRole("alert").textContent).toBe("Microsoft wants to see you.");
  // Any other end of a sign-in was in front of the player.
  await now({ type: "signedOut", problem: { code: "signIn", message: "No." }, failed: "xbox" });
  await screen.findByRole("link", { name: "Account Not signed in" });
});

test("a core that cannot say how far the sign-in is does not leave the screen waiting", async () => {
  isBroken = { code: "internal", message: "Something went wrong inside MC Launcher. Try again." };
  await open();

  expect((await screen.findByRole("alert")).textContent).toBe("Something went wrong inside MC Launcher. Try again.");
  button("Sign in with Microsoft");
});

test("the sign-in stands beside the sidebar, with one button, and every item leaves it", async () => {
  await open();

  const account = screen.getByRole("link", { name: "Account Not signed in" });
  expect(document.querySelectorAll("[aria-current]")).toHaveLength(1);
  expect(account.getAttribute("aria-current")).toBe("page");
  expect(screen.queryByRole("link", { name: "Not now" })).toBeNull();
  expect(screen.queryByText(/only launcher/)).toBeNull();
  expect(within(screen.getByRole("main")).getAllByRole("button").map((each) => each.textContent)).toEqual([
    "Sign in with Microsoft",
    "Use a code on another device",
  ]);
  screen.getByText(/^Not an official Minecraft product\./);
  screen.getByText(/Your password never reaches MC Launcher\./);
  expect(screen.getByRole("alert").textContent).toBe("");

  // One that goes on is there on coming back.
  await now({ type: "inBrowser" });
  await leave();
  expect(asked).not.toContain("cancel_sign_in");
  fireEvent.click(screen.getByRole("link", { name: "Account Signing in" }));
  await screen.findByText("Waiting for your browser");
});

test("while the browser is open, the page can be opened again and the wait can be cancelled", async () => {
  await open();
  await press("Sign in with Microsoft");
  await now({ type: "inBrowser" });

  expect(card()).toMatch(/^Waiting for your browser/);
  // There is nothing to start a second time.
  expect(screen.queryByRole("button", { name: "Sign in with Microsoft" })).toBeNull();
  expect(document.querySelector(".button-primary")).toBeNull();
  await press("Open the page again");
  button("Cancel").focus();
  await press("Cancel");
  await now({ type: "signedOut", problem: { code: "cancelled", message: "The sign-in was cancelled." }, failed: null });

  expect(asked).toEqual(["start_sign_in", "open_sign_in_page", "cancel_sign_in"]);
  expect(document.activeElement).toBe(button("Sign in with Microsoft"));
  // The player wanted it, so it is told and is no problem.
  expect(card()).toBe("The sign-in was cancelled.");
  expect(screen.getByRole("alert").textContent).toBe("");
});

test("the keyboard stays on the screen when the sign-in goes on", async () => {
  await open();

  // From a button that goes away to the first one that comes.
  button("Sign in with Microsoft").focus();
  await now({ type: "inBrowser" });
  expect(document.activeElement).toBe(button("Open the page again"));
  // The browser comes to the front: the button is told, and stays the one that has the keyboard here.
  fireEvent.blur(button("Open the page again"));
  await now({ type: "finishing" });
  expect(document.activeElement).toBe(button("Cancel"));
  await now(signedIn);
  expect(document.activeElement).toBe(button("Go to your instances"));

  // On the steps, which go away with the sign-in: when it is done, and when the player stops it.
  for (const [end, next] of [
    [signedIn, "Go to your instances"],
    [
      { type: "signedOut", problem: { code: "cancelled", message: "Cancelled." }, failed: null },
      "Sign in with Microsoft",
    ],
  ] as const) {
    await now({ type: "askingXbox" });
    document.querySelector("summary")!.focus();
    await now(end);
    expect(document.activeElement).toBe(button(next));
  }

  // Elsewhere it is left alone, and so is a keyboard that is nowhere.
  await now({ type: "inBrowser" });
  button("Cancel").focus();
  button("Cancel").blur();
  await now(signedOut);
  expect(document.activeElement).toBe(document.body);
});

test("a second press right after the first does not press the button that came instead", async () => {
  await open();
  button("Sign in with Microsoft").focus();
  await now({ type: "inBrowser" });
  const clock = vi.spyOn(performance, "now");
  /** Whether the browser goes on, and presses the button that has the keyboard. */
  const presses = (key: string, later: number) => {
    clock.mockReturnValue(at + later);
    return fireEvent.keyDown(document.activeElement!, { key });
  };
  const at = performance.now();

  expect(document.activeElement).toBe(button("Open the page again"));
  expect([presses("Enter", 150), presses(" ", 400), presses("Tab", 150)]).toEqual([false, false, true]);
  expect(presses("Enter", 600)).toBe(true);
  // Whoever has gone on to another button means that one.
  button("Cancel").focus();
  expect(presses("Enter", 150)).toBe(true);
  // After Cancel the one that starts it again is there.
  await now(signedOut);
  expect(document.activeElement).toBe(button("Sign in with Microsoft"));
  expect(presses("Enter", 300)).toBe(false);
  clock.mockRestore();
});

test("how a sign-in ended is said, and is gone with the next one", async () => {
  await open();
  const message = "Microsoft could not finish the sign-in. Sign in again.";

  await now({ type: "signedOut", problem: { code: "signIn", message }, failed: "xbox" });
  expect(screen.getByRole("alert").textContent).toBe(message);
  expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  button("Sign in with Microsoft");
  button("Use a code on another device");

  await now({ type: "inBrowser" });
  expect(screen.getByRole("alert").textContent).toBe("");
});

test("a sign-in that will not last says so and makes no other promise", async () => {
  await open();
  const message = "Windows did not keep your sign-in. You are signed in until you close MC Launcher.";
  const promise = "MC Launcher keeps you signed in, also after a restart.";

  await now(signedIn);
  screen.getByText(promise, { exact: false });

  await now({ ...signedIn, problem: { code: "storage", message } });
  expect(screen.getByRole("alert").textContent).toBe(message);
  expect(screen.queryByText(promise, { exact: false })).toBeNull();
  button("Go to your instances");
});

test("a press that does not work says why, until something else happens", async () => {
  const message = "MC Launcher could not open your browser.";
  const alert = () => screen.getByRole("alert").textContent;
  await open();
  await now({ type: "inBrowser" });

  refusal = { code: "unavailable", message };
  await press("Open the page again");
  expect(alert()).toBe(message);

  // The next press that works.
  refusal = undefined;
  await press("Open the page again");
  expect(alert()).toBe("");

  // The player finishes in the page that was open already.
  refusal = { code: "unavailable", message };
  await press("Open the page again");
  await now(signedIn);
  expect(alert()).toBe("");

  // Or the sign-in ends, and its own reason counts.
  await now({ type: "inBrowser" });
  await press("Open the page again");
  await now({ type: "signedOut", problem: { code: "signIn", message: "Sign in again." }, failed: "microsoft" });
  expect(alert()).toBe("Sign in again.");
});

test("an answer that is older than an event does not count", async () => {
  let answer = () => {};
  hold = new Promise((done) => (answer = done));
  await open();

  await now({ type: "inBrowser" });
  await act(async () => {
    answer();
    await new Promise((done) => setTimeout(done, 0));
  });

  screen.getByText("Waiting for your browser");
});

test("after the browser the launcher finishes, and the way goes on to the instances", async () => {
  await open();

  await now({ type: "finishing" });
  expect(card()).toMatch(/^Signing you in/);
  expect(screen.queryByRole("button", { name: "Open the page again" })).toBeNull();
  button("Cancel");

  await now(signedIn);
  screen.getByRole("heading", { level: 1, name: "Welcome, PixelMarten" });
  // A screen reader hears it.
  expect(screen.getAllByRole("status")[0]!.textContent).toBe(
    "Welcome, PixelMartenYour account owns Minecraft: Java Edition. MC Launcher keeps you signed in, also after a restart.",
  );
  expect(card()).toBe("");
  expect(screen.queryByText(/password/)).toBeNull();
  expect(within(screen.getByRole("main")).queryByRole("link")).toBeNull();
  expect(within(screen.getByRole("main")).getAllByRole("button")).toHaveLength(1);
  fireEvent.click(button("Go to your instances"));

  const account = await screen.findByRole("link", { name: "PixelMarten Microsoft account" });
  expect(account.getAttribute("href")).toBe("#/account");
  // The head of the skin, pixel by pixel.
  const pixels = [...account.querySelectorAll("rect")];
  expect(pixels.map((pixel) => pixel.getAttribute("fill"))).toEqual(face);
  const red = pixels[9]!;
  expect([red.getAttribute("x"), red.getAttribute("y")]).toEqual(["1", "1"]);
});

test("a player whose skin did not come has the plain silhouette", async () => {
  await open();
  await now({ type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null });
  fireEvent.click(button("Go to your instances"));

  const account = await screen.findByRole("link", { name: "PixelMarten Microsoft account" });
  expect(account.querySelectorAll("rect")).toHaveLength(0);
  expect(account.querySelectorAll("svg")).toHaveLength(1);
});

test("a code for another device is shown with its address, and can be copied", async () => {
  const copied: string[] = [];
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: (text: string) => Promise.resolve(copied.push(text)) },
  });
  await open();

  button("Use a code on another device").focus();
  await press("Use a code on another device");
  expect(asked).toEqual(["start_sign_in_with_code"]);
  await now({ type: "gettingCode" });
  // The link is gone, and the keyboard is not.
  expect(screen.queryByRole("button", { name: "Use a code on another device" })).toBeNull();
  const cancel = button("Cancel");
  expect(document.activeElement).toBe(cancel);

  await now({ type: "withCode", code: "ABCD2345", address: "www.microsoft.com/link" });
  expect(card()).toMatch(/open this address and type the code\..*www\.microsoft\.com\/linkABCD2345$/);
  expect(document.activeElement).toBe(cancel);
  expect(screen.queryByRole("button", { name: "Open the page again" })).toBeNull();
  await press("Copy the code");
  expect(copied).toEqual(["ABCD2345"]);
  await screen.findByText("Copied. You can paste it now.");

  await now(signedIn);
  expect(screen.queryByText("ABCD2345")).toBeNull();
});

test("a code can take the place of a browser that does not come back", async () => {
  await open();
  await now({ type: "inBrowser" });

  await press("Use a code on another device");

  expect(asked).toEqual(["start_sign_in_with_code"]);
});

test("the sidebar says that a sign-in with a code goes on", async () => {
  await open();
  await now({ type: "gettingCode" });
  await leave();

  await screen.findByRole("link", { name: "Account Signing in" });
  await now({ type: "withCode", code: "ABCD2345", address: "www.microsoft.com/link" });
  screen.getByRole("link", { name: "Account Signing in" });
  await now({ type: "loadingProfile" });
  screen.getByRole("link", { name: "Account Signing in" });
});

test("a sign-in that began before the screen was there is shown", async () => {
  state = { type: "inBrowser" };

  await open();

  screen.getByText("Waiting for your browser");
});

const fold = () => screen.getByRole<HTMLDetailsElement>("group");
/** A press on the line of the steps. The browser tells the page a moment later. */
const pressFold = () =>
  act(async () => {
    fireEvent.click(fold().querySelector("summary")!);
    await new Promise((told) => setTimeout(told));
  });
/** The steps as they are read, each with its line. */
const listed = () =>
  [...fold().querySelectorAll("li")].map((each) =>
    [".row-name", ".step-word"].flatMap((part) => each.querySelector(part)?.textContent ?? []).join(": "),
  );

test("the steps are listed when the player asks, and say how far the sign-in is", async () => {
  await open();
  expect(screen.queryByRole("group")).toBeNull();

  await now({ type: "inBrowser" });
  expect(fold().open).toBe(false);
  expect(fold().querySelector("summary")!.textContent.trim()).toBe(
    "What is MC Launcher doing? Step 1 of 4: Microsoft sign-in",
  );
  await pressFold();
  expect(fold().open).toBe(true);
  expect(listed()).toEqual(["Microsoft sign-in: In progress", "Xbox Live", "Minecraft licence", "Profile and skin"]);
  for (const type of ["gettingCode", "finishing"] as const) {
    await now({ type });
    screen.getByText("Step 1 of 4: Microsoft sign-in");
  }

  await now({ type: "askingXbox" });
  screen.getByText("MC Launcher is asking Xbox Live about your account.");
  screen.getByText("Step 2 of 4: Xbox Live");
  expect(listed().slice(0, 2)).toEqual(["Microsoft sign-in: Done", "Xbox Live: In progress"]);
  expect(fold().querySelector("[aria-current=step]")!.textContent).toContain("Xbox Live");
  screen.getByText("In Windows Credential Manager, never in a file or a log.");
  // Cancel is there to the end.
  button("Cancel");

  await now({ type: "askingMinecraft" });
  screen.getByText("MC Launcher is signing you in to Minecraft and checking your licence.");
  screen.getByText("Step 3 of 4: Minecraft licence");
  await now({ type: "loadingProfile" });
  screen.getByText("MC Launcher is loading your player name and skin.");
  screen.getByText("Step 4 of 4: Profile and skin");
  button("Cancel");
  // It stays as the player left it.
  expect(fold().open).toBe(true);

  await now(signedIn);
  expect(screen.queryByRole("group")).toBeNull();
});

test("the steps open by themselves when one fails, and can be closed again", async () => {
  await open();
  await now({ type: "askingXbox" });
  expect(fold().open).toBe(false);

  await now({ type: "signedOut", problem: { code: "account", message: "No Xbox profile." }, failed: "xbox" });

  expect(screen.getByRole("alert").textContent).toBe("No Xbox profile.");
  expect(fold().open).toBe(true);
  screen.getByText("Step 2 of 4 did not work: Xbox Live");
  expect(listed()).toEqual([
    "Microsoft sign-in: Done",
    "Xbox Live: Did not work",
    "Minecraft licence",
    "Profile and skin",
  ]);
  await pressFold();
  expect(fold().open).toBe(false);

  // The next one that fails is a new one.
  await now({ type: "inBrowser" });
  expect(fold().open).toBe(false);
  await now({ type: "signedOut", problem: { code: "network", message: "No answer." }, failed: "licence" });
  expect(fold().open).toBe(true);
  screen.getByText("Step 3 of 4 did not work: Minecraft licence");
  await now({ type: "signedOut", problem: { code: "account", message: "No profile." }, failed: "profile" });
  screen.getByText("Step 4 of 4 did not work: Profile and skin");

  // The player did not ask for the list, so the next try begins without it.
  await now({ type: "inBrowser" });
  expect(fold().open).toBe(false);

  // Whoever asked for it keeps it, also after a failure.
  await pressFold();
  await now({ type: "signedOut", problem: { code: "network", message: "No answer." }, failed: "microsoft" });
  await now({ type: "inBrowser" });
  expect(fold().open).toBe(true);
});

test("a sign-in that the player stopped lists no steps", async () => {
  await open();
  await now({ type: "askingXbox" });

  await now({ type: "signedOut", problem: { code: "cancelled", message: "Cancelled." }, failed: null });

  expect(screen.queryByRole("group")).toBeNull();
});
