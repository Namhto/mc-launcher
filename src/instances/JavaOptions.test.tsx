import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { CoreError, ExtraOption, Gc, Instance, InstanceChange, JavaOptions, JavaTest, Origin, SignIn } from "../core/bindings";
import { entriesOf } from "../parts/dropdown-in-tests";
import { addressOfInstance } from "../shell/route";
import { InstanceScreen } from "./InstanceScreen";

/** What the core has on the disk, and what it was asked to change. */
const AUTOMATIC: Gc["set"] = { value: "automatic", origin: { type: "game" } };
let saved: Instance;
let changes: InstanceChange[];
/** What the core says about the options. */
let options: JavaOptions;
/** Whether the core cannot say anything about them. */
let isBroken: boolean;
/** What the Java of the instance says to them, and what the core was asked to play. */
let tested: JavaTest | CoreError | Promise<never>;
/** How often a test was ended before it had an answer. */
let stopped: number;
let played: unknown[];
/** Whether the file of the instance cannot be written. */
let isReadOnly: boolean;

const one = (text: string, more: Partial<ExtraOption> = {}): ExtraOption => ({ text, origin: { type: "instance" }, fate: "used", about: null, ...more });
const launcher: Origin = { type: "launcher" };

afterEach(() => window.history.replaceState(null, "", "/"));

beforeEach(() => {
  saved = {
    id: "survival",
    name: "Survival",
    game: { version: "26.4.1", type: "release" },
    loader: null,
    worlds: 0,
    mods: 0,
    resourcePacks: 0, shaderPacks: 0, packInGame: false,
    lastPlayed: null,
    window: null,
    java: { extraArgs: ["-Da=1"] },
    installed: true,
    colour: "green",
    presets: [],
    modpack: false,
  };
  changes = [];
  const gc: Gc = { set: AUTOMATIC, inherited: AUTOMATIC, used: "automatic", missing: [] };
  options = { gc, version: 25, extra: [one("-Da=1")], runs: [{ value: "-Xmx4096M", origin: launcher }], others: { type: "known", data: 11 } };
  tested = { accepts: true, text: "Java 25 accepts them.", startsWithout: true, isMemory: false };
  played = [];
  stopped = 0;
  isBroken = false;
  isReadOnly = false;
  mockIPC((command, args) => {
    if (command === "tasks" || command === "running_games") return [];
    if (command === "instance") return structuredClone(saved);
    if (command === "java_options") {
      if (isBroken) throw { code: "storage", message: "The file is damaged." } as unknown as Error;
      return structuredClone(options);
    }
    if (command === "test_java_options") {
      if ("code" in tested) throw tested as unknown as Error;
      return tested;
    }
    if (command === "stop_java_test") return void stopped++;
    if (command === "launch_of") return null;
    if (command === "game_log") return { lines: [], first: 0, next: 0 };
    if (command === "play") {
      played.push((args as { wish: unknown }).wish);
      return { type: "task", data: 1 };
    }
    if (command === "fabric_versions") return { support: { type: "notSupported" }, problem: null };
    if (command === "settings") return { settings: { whenGameStarts: "keepOpen", gameWindow: "maximised" }, problem: null };
    if (command === "change_instance") {
      const { change } = args as { change: InstanceChange };
      if (isReadOnly) throw { code: "storage", message: "MC Launcher could not save the file." } as unknown as Error;
      changes.push(change);
      if (change.data === "nothing") throw { code: "invalidInput", message: "There is no Java option in this." } as unknown as Error;
      if (change.type === "collector") {
        const { gc } = options;
        gc.set = change.data ? { value: change.data, origin: { type: "instance" } } : gc.inherited;
        gc.used = gc.set.value;
      }
      const text = typeof change.data === "string" ? change.data : "";
      if (change.type === "addJavaOptions") options.extra.push(one(text));
      if (change.type === "removeJavaOption") options.extra = options.extra.filter((option) => option.text !== text);
      const fate = change.type === "dropJavaOption" ? "dropped" : "used";
      if (change.type === "dropJavaOption" || change.type === "useJavaOption")
        options.extra = options.extra.map((option) => (option.text === text ? { ...option, fate } : option));
      return structuredClone(saved);
    }
    return null;
  }, { shouldMockEvents: true });
});

const signedIn: SignIn = { type: "signedIn", player: { name: "PixelMarten", face: null }, problem: null };
/** Until the core has given what the screen asked it for. */
const settle = () => act(() => new Promise((done) => setTimeout(done, 5)));
const open = async (part: "java" | "settings" = "java", signIn?: SignIn) => {
  window.location.hash = addressOfInstance("survival", part);
  render(<InstanceScreen id="survival" signIn={signIn} heading={createRef()} />);
  await settle();
};
const rows = () => [...document.querySelectorAll(".java-row")].map((row) => row.querySelector(".row-words")!.textContent);
const field = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Add a Java option" });
const news = () => within(field().closest("form")!).getByRole("status").textContent;
const add = (text: string) => {
  fireEvent.change(field(), { target: { value: text } });
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
};

test("More options of the settings lead to the Java options, and those back", async () => {
  await open("settings");
  expect(screen.getByText("Changed")).toBeTruthy();
  const link = screen.getByRole("link", { name: "Java options 1 extra option" });
  link.focus();
  fireEvent.click(link);

  const title = await screen.findByRole("heading", { name: "Java options" });
  expect(window.location.hash).toBe("#/instance/survival/java");
  await waitFor(() => expect(document.activeElement).toBe(title));
  const tab = within(screen.getByRole("navigation")).getByRole("link", { name: "Settings" });
  expect(tab.getAttribute("aria-current")).toBe("page");

  const [back] = screen.getAllByRole("link", { name: "Settings" }).filter((link) => link !== tab);
  back!.focus();
  fireEvent.click(back!);
  await screen.findByRole("textbox", { name: "Name" });
  await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 })));
});

test.each([
  [{}, "Nothing extra is set", false],
  [{ droppedArgs: ["-Db=1"] }, "1 usual option left out", true],
  [{ gc: "zgc" as const }, "Garbage collector: ZGC", true],
  [{ gc: "g1" as const, extraArgs: ["-Da=1"] }, "Garbage collector: G1 · 1 extra option", true],
  [{ extraArgs: ["-Da=1", "-Dc=1"], droppedArgs: ["-Db=1"] }, "2 extra options, and 1 left out", true],
])("the settings say in short what is set: %o", async (java, line, isChanged) => {
  saved.java = java;
  await open("settings");

  screen.getByRole("link", { name: `Java options ${line}` });
  expect(screen.queryByText("Changed") !== null).toBe(isChanged);
});

test("each option says what it does, where it comes from, or why it is ignored", async () => {
  options.extra = [
    one("-Dall=1", { origin: launcher, about: "What it does." }),
    one("-Dstrange=1", { origin: { type: "preset", data: "heavy" } }),
    one("-Xmx8G", { fate: "setAsMemory" }),
    one("-Xms8G", { fate: "aboveTheMemory", about: "What it does." }),
    one("-XX:+UseZGC", { fate: "setAsCollector" }),
    one("-XX:+UseG1GC", { fate: "replaced" }),
    one("-cp x", { fate: "owned" }),
    one("-version", { fate: "endsJava" }),
    one("@file", { fate: "notAnOption" }),
    one("-Dnot=1", { origin: launcher, fate: "dropped" }),
  ];
  await open();

  expect(rows()).toEqual([
    "-Dall=1What it does.",
    "-Dstrange=1MC Launcher does not know this one. Java gets it as it stands.",
    "-Xmx8GIgnored: the memory is set with the slider. Go to the slider",
    "-Xms8GIgnored: this is more memory than the slider allows. Go to the slider",
    "-XX:+UseZGCIgnored: the garbage collector is chosen above. Go to the choice",
    "-XX:+UseG1GCIgnored: another option below says how Java frees memory.",
    "-cp xIgnored: MC Launcher or the game sets this, so that the game starts.",
    "-versionIgnored: with it, Java starts no game.",
    "@fileIgnored: Java would not take this as an option.",
    "-Dnot=1Left out for this instance.",
  ]);
  const struck = [...document.querySelectorAll("s.java-option")].map((option) => option.textContent);
  expect(struck).toEqual(options.extra.filter(({ fate }) => fate !== "used").map(({ text }) => text));
  const origins = [...document.querySelectorAll(".java-from")].map((origin) => origin.textContent);
  expect(origins).toEqual(["As usual", "From the preset", ...Array<string>(7).fill("This instance"), "As usual"]);
  const [slider] = screen.getAllByRole("link", { name: "Go to the slider" });
  expect(slider!.getAttribute("href")).toBe("#/instance/survival/settings");
});

test("a line goes to the core as it was typed, and one without an option stays in the field", async () => {
  await open();
  add(" -Db=1  -Dc=1");

  await waitFor(() => expect(news()).toMatch(/^Added\. Of a whole/));
  expect(changes).toEqual([{ type: "addJavaOptions", data: " -Db=1  -Dc=1" }]);
  expect(field().value).toBe("");
  await waitFor(() => expect(rows()).toHaveLength(2));

  add("nothing");
  await waitFor(() => expect(news()).toBe("There is no Java option in this."));
  expect(field().value).toBe("nothing");
  // It is not true of what is typed next.
  fireEvent.change(field(), { target: { value: "-Dd=1" } });
  expect(news()).toBe("Of a whole launch command, MC Launcher takes only the Java options.");
});

test("why an option stays is said above the rows and in view, each time", async () => {
  const scrolled = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  isReadOnly = true;
  await open();
  // Else it could go to a row that nobody has pressed.
  (document.activeElement as HTMLElement).blur();
  const press = () => fireEvent.click(screen.getByRole("button", { name: "Remove -Da=1" }));
  const problem = () => screen.getAllByRole("alert").map((alert) => alert.textContent).join("");
  for (const time of [1, 2]) {
    press();
    await waitFor(() => expect(problem()).toBe("MC Launcher could not save the file."));
    expect(scrolled).toHaveBeenCalledTimes(time);
    // The options are read again after each change, also after a refused one. The next press comes after that.
    await settle();
  }
  expect(rows()).toHaveLength(1);
  expect(news()).not.toContain("Removed");

  // It goes with the next change that is saved, and the keyboard stays where it is.
  isReadOnly = false;
  fireEvent.change(field(), { target: { value: "-Dc=1" } });
  fireEvent.submit(field().form!);
  await waitFor(() => expect(rows()).toHaveLength(2));
  expect(problem()).toBe("");
  expect(document.activeElement).toBe(document.body);
});

test("the lines of a text that is pasted stay apart", async () => {
  await open();
  fireEvent.change(field(), { target: { value: "-Da=1 " } });
  field().setSelectionRange(6, 6);
  const paste = (text: string) => {
    const event = createEvent.paste(field(), { clipboardData: { getData: () => text } });
    fireEvent(field(), event);
    return event.defaultPrevented;
  };

  expect(paste("java \\\r\n  -Db=C:\\x\\\n-Dc=1 ^\n-Dd=1\n")).toBe(true);
  expect(field().value).toBe("-Da=1 java -Db=C:\\x\\ -Dc=1 -Dd=1 ");
  // The page does that itself.
  expect(paste("-De=1 -Df=1")).toBe(false);
});

test("an option of the instance is removed, and the keyboard goes on from the next one", async () => {
  // Two have a button in their line as well.
  options.extra = [one("-XX:+UseZGC", { fate: "setAsCollector" }), one("-Da=1"), one("-XX:+UseG1GC", { fate: "setAsCollector" })];
  await open();
  const remove = (name: string) => screen.getByRole("button", { name: `Remove ${name}` });
  const press = (name: string) => {
    remove(name).focus();
    fireEvent.click(remove(name));
  };

  press("-Da=1");
  await waitFor(() => expect(document.activeElement).toBe(remove("-XX:+UseG1GC")));
  expect(changes).toEqual([{ type: "removeJavaOption", data: "-Da=1" }]);
  expect(news()).toBe("Removed: -Da=1");
  press("-XX:+UseG1GC");
  await waitFor(() => expect(document.activeElement).toBe(field()));
  press("-XX:+UseZGC");
  await waitFor(() => expect(rows()).toEqual([]));
  expect(document.activeElement).toBe(field());
});

test("an option from elsewhere is left out for this instance and used again with the same button", async () => {
  options.extra = [one("-Da=1", { origin: launcher })];
  await open();
  const button = screen.getByRole("button", { name: "Leave out -Da=1" });
  button.focus();
  fireEvent.click(button);

  await waitFor(() => expect(button.textContent).toBe("Use again"));
  expect(button.getAttribute("aria-label")).toBe("Use again: -Da=1");
  expect(document.activeElement).toBe(button);
  fireEvent.click(button);
  await waitFor(() => expect(rows()[0]).toContain("does not know"));
  expect(changes.map(({ type }) => type)).toEqual(["dropJavaOption", "useJavaOption"]);
});

test("the preview names every option with who set it, and counts the others", async () => {
  options.runs = [
    { value: "-XX:+UseZGC", origin: { type: "game" } },
    { value: "-Xmx4096M", origin: launcher },
    { value: "-Da=1", origin: { type: "instance" } },
  ];
  await open();

  const runs = within(screen.getByRole("list", { hidden: true })).getAllByRole("listitem", { hidden: true });
  expect(runs.map((item) => item.textContent)).toEqual(["-XX:+UseZGC Suggested by Mojang", "-Xmx4096M As usual", "-Da=1 This instance"]);
  screen.getByText("Java also gets 11 options that the game and MC Launcher need.");
});

test("before the game is installed the preview says that something may be missing", async () => {
  options.others = { type: "notInstalled" };
  await open();

  screen.getByText("The game is not installed yet. Its version may add options of its own.");
  expect(screen.queryByRole("link", { name: "Go to the settings" })).toBeNull();
});

test("what came of Add is brought into view, also below the rows that it has added", async () => {
  await open();
  /** What was brought into view, and how many rows there were then. */
  const scrolled: [Element, number][] = [];
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (this: Element) {
    scrolled.push([this, rows().length]);
  });
  const line = within(field().closest("form")!).getByRole("status");

  add("-Db=1");
  await waitFor(() => expect(rows()).toHaveLength(2));
  expect(scrolled.at(-1)).toEqual([line, 2]);
  // Nor does the page move when the player has scrolled away and comes back to the window.
  const once = scrolled.length;
  act(() => void window.dispatchEvent(new Event("focus")));
  await settle();
  expect(scrolled).toHaveLength(once);
  add("nothing");
  await waitFor(() => expect(news()).toContain("There is no Java option"));
  expect(scrolled.at(-1)).toEqual([line, 2]);
  expect(scrolled.length).toBeGreaterThan(once);

  // Whoever removes an option stays where its row was.
  const before = scrolled.length;
  fireEvent.click(screen.getByRole("button", { name: "Remove -Db=1" }));
  await waitFor(() => expect(rows()).toHaveLength(1));
  expect(scrolled).toHaveLength(before);
});

test("a version that cannot be read is not said to be missing", async () => {
  options.others = { type: "unreadable" };
  options.version = null;
  await open();

  // Below the options, and at the test, which has to wait for it.
  expect(screen.getAllByText("MC Launcher cannot read which options the version adds. Check game files, under More options, repairs that.")).toHaveLength(2);
  const checks = screen.getAllByRole("link", { name: "Go to the settings" });
  expect(checks.map((check) => check.getAttribute("href"))).toEqual(Array(2).fill("#/instance/survival/settings"));
});

test("why there is nothing to see is said", async () => {
  isBroken = true;
  await open();

  await screen.findByText("The file is damaged.");
  expect(screen.queryByRole("textbox")).toBeNull();
});

const testRow = () => document.querySelector<HTMLElement>(".java-test")!;
const pressTest = () => fireEvent.click(within(testRow()).getByRole("button", { name: "Test" }));
const said = () => within(testRow()).getByRole("status").textContent;
const START = { name: "Start once without the extra options" };

test("Test says what Java makes of the options, until they change", async () => {
  await open();
  within(testRow()).getByText("Test the options with Java 25");
  expect(said()).toBe("Starts Java with them, without the game");

  pressTest();
  await waitFor(() => expect(said()).toBe("Java 25 accepts them."));
  expect(screen.queryByRole("button", START)).toBeNull();

  options.runs.push({ value: "-Db=1", origin: { type: "instance" } });
  add("-Db=1");
  await waitFor(() => expect(said()).toBe("Starts Java with them, without the game"));
});

test("a failed test offers to start once without the options, and the logs show how that goes", async () => {
  tested = { accepts: false, text: "Java 25 does not know -XX:+Nonsense.", startsWithout: true, isMemory: false };
  await open("java", signedIn);

  pressTest();
  await waitFor(() => expect(said()).toBe("Java 25 does not know -XX:+Nonsense."));
  fireEvent.click(screen.getByRole("button", START));

  expect(played).toEqual([{ despiteMods: false, withoutOptions: true, withoutBackup: false }]);
  expect(window.location.hash).toBe("#/instance/survival/logs");
});

test.each([
  ["nobody is signed in", undefined, true],
  ["Java does not start without them either", signedIn, false],
])("no start is offered when %s", async (_, signIn, startsWithout) => {
  tested = { accepts: false, text: "The computer cannot give that much.", startsWithout, isMemory: true };
  await open("java", signIn);

  pressTest();
  await waitFor(() => expect(said()).toBe("The computer cannot give that much."));
  expect(within(testRow()).getByRole("link", { name: "Go to the slider" }).getAttribute("href")).toBe("#/instance/survival/settings");
  expect(screen.queryByRole("button", START)).toBeNull();
});

test("a test that cannot be made says why", async () => {
  tested = { code: "javaDoesNotStart", message: "Java cannot be started." };
  await open();

  pressTest();
  await waitFor(() => expect(said()).toBe("Java cannot be started."));
});

test("there is a test only for options, and only once the Java is there", async () => {
  options.version = null;
  await open();
  within(testRow()).getByText("Test the options");
  expect(said()).toMatch(/^The game is not installed yet/);
  const button = within(testRow()).getByRole("button", { name: "Test" });
  expect(button.getAttribute("aria-disabled")).toBe("true");
  pressTest();
  expect(said()).toMatch(/^The game is not installed yet/);

  options.extra = [];
  fireEvent.click(screen.getByRole("button", { name: "Remove -Da=1" }));
  await waitFor(() => expect(testRow()).toBeNull());
});

const collector = () => screen.getByRole("combobox", { name: "Garbage collector" });
/** What stands below the name of the choice. */
const aboutIt = () => collector().closest(".row")!.querySelector(".row-line")!.textContent;
const pick = (name: RegExp) => {
  entriesOf(collector());
  fireEvent.click(screen.getByRole("option", { name }));
};

test("the garbage collector is chosen from three, each with when it is right", async () => {
  await open();
  expect(collector().textContent).toBe("Automatic");
  expect(entriesOf(collector())).toEqual([
    "Automatic What suits the version of the game. Right for almost everyone.",
    "G1 Needs less memory than ZGC. For when a mod or a guide asks for it.",
    "ZGC Very short pauses, for more memory. For when the game stutters and has 8\u00a0GB or more.",
  ]);

  pick(/^ZGC/);
  await waitFor(() => expect(collector().textContent).toBe("ZGC"));
  expect(aboutIt()).toMatch(/^How Java frees memory. Very short pauses/);
  // As usual is no choice of its own.
  pick(/^Automatic/);
  await waitFor(() => expect(collector().textContent).toBe("Automatic"));
  expect(changes).toEqual([
    { type: "collector", data: "zgc" },
    { type: "collector", data: null },
  ]);

  options.gc.inherited = { value: "zgc", origin: launcher };
  act(() => void window.dispatchEvent(new Event("focus")));
  await settle();
  pick(/^G1/);
  await waitFor(() => expect(collector().textContent).toBe("G1"));
  pick(/^Automatic/);
  await waitFor(() => expect(changes.at(-1)).toEqual({ type: "collector", data: "automatic" }));
});

test("the settings say what a preset brings", async () => {
  saved.java = {};
  saved.presets = ["heavy"];
  const origin: Origin = { type: "preset", data: "heavy" };
  const ofThePreset = { value: "g1" as const, origin };
  options.gc = { set: ofThePreset, inherited: ofThePreset, used: "g1", missing: [] };
  options.extra = [one("-server", { origin }), one("-Dmine=1", { origin, fate: "notJustTuning" })];
  await open("settings");
  screen.getByRole("link", { name: "Java options Garbage collector: G1 · 1 extra option · From the preset" });
  expect(screen.queryByText("Changed")).toBeNull();

  options.extra.push(one("-Da=1"));
  act(() => void window.dispatchEvent(new Event("focus")));
  await screen.findByRole("link", { name: "Java options Garbage collector: G1 · 2 extra options" });

  // The instance goes back from its preset.
  saved.presets = [];
  act(() => void window.dispatchEvent(new Event("focus")));
  await screen.findByRole("link", { name: "Java options Nothing extra is set" });
});

test("one that this Java does not have cannot be chosen, and one that is set says so", async () => {
  options.version = 8;
  options.gc = { set: { value: "zgc", origin: { type: "instance" } }, inherited: AUTOMATIC, used: "automatic", missing: ["zgc"] };
  await open();

  expect(collector().textContent).toBe("ZGC");
  expect(aboutIt()).toBe("How Java frees memory.  Java 8, which this instance runs on, has no ZGC, so Automatic holds.");
  pick(/^ZGC Java 8, which this instance runs on, has no ZGC\.$/);
  expect(changes).toEqual([]);
  // It goes away with a choice that this Java has.
  pick(/^Automatic/);
  await waitFor(() => expect(collector().textContent).toBe("Automatic"));
  expect(changes).toEqual([{ type: "collector", data: null }]);
  expect(aboutIt()).toMatch(/^How Java frees memory. What suits/);
  pick(/^ZGC Java 8/);
  await settle();
  expect(changes).toHaveLength(1);
});

test("the choice of a preset holds until the instance has its own, and is one press away then", async () => {
  const ofThePreset = { value: "g1" as const, origin: { type: "preset" as const, data: "heavy" } };
  options.gc = { set: ofThePreset, inherited: ofThePreset, used: "g1", missing: [] };
  await open();
  const row = within(collector().closest<HTMLElement>(".row")!);
  row.getByText("From the preset");

  pick(/^Automatic/);
  const back = await row.findByRole("button", { name: "Back to the preset's G1" });
  expect(row.queryByText("From the preset")).toBeNull();
  back.focus();
  fireEvent.click(back);
  await waitFor(() => expect(collector().textContent).toBe("G1"));
  expect(document.activeElement).toBe(collector());
  expect(changes).toEqual([
    { type: "collector", data: "automatic" },
    { type: "collector", data: null },
  ]);
  expect(row.queryByRole("button", { name: /^Back to/ })).toBeNull();
});

test("a usual choice that this Java does not have can be given back all the same", async () => {
  options.version = 8;
  options.gc = { set: { value: "g1", origin: { type: "instance" } }, inherited: { value: "zgc", origin: launcher }, used: "g1", missing: ["zgc"] };
  await open();
  fireEvent.click(screen.getByRole("button", { name: "Back to the usual ZGC" }));
  await waitFor(() => expect(changes).toEqual([{ type: "collector", data: null }]));
});

test("an option of a preset that may do more than tune Java says how to use it", async () => {
  options.extra = [one("-javaagent:C:/a.jar", { origin: { type: "preset", data: "heavy" }, fate: "notJustTuning" })];
  await open();
  expect(rows()).toEqual(["-javaagent:C:/a.jarIgnored: it is from a preset, and may do more than tune Java. Add it below if you trust it."]);
  screen.getByRole("button", { name: "Leave out -javaagent:C:/a.jar" });
});

test("an option that is left out for nothing can be taken away", async () => {
  options.extra = [one("-Dgone=1", { fate: "droppedForNothing" })];
  await open();
  expect(rows()).toEqual(["-Dgone=1Left out, but no preset or setting names it any more."]);
  fireEvent.click(screen.getByRole("button", { name: "Remove -Dgone=1" }));
  await waitFor(() => expect(changes).toEqual([{ type: "useJavaOption", data: "-Dgone=1" }]));
});

test("a choice that cannot be saved stays as it was, and says why", async () => {
  isReadOnly = true;
  await open();

  pick(/^G1/);
  await waitFor(() => expect(collector().closest(".row")!.textContent).toContain("MC Launcher could not save the file."));
  expect(collector().textContent).toBe("Automatic");
});

test("an option that the choice overrules leads to it", async () => {
  options.extra = [one("-XX:+UseZGC", { fate: "setAsCollector" })];
  await open();

  fireEvent.click(screen.getByRole("button", { name: "Go to the choice" }));
  expect(document.activeElement).toBe(collector());
});

test("a test that nobody waits for any more is ended", async () => {
  await open();
  pressTest();
  await within(testRow()).findByText("Java 25 accepts them.");
  cleanup();
  expect(stopped).toBe(0);

  tested = new Promise(() => {});
  await open();
  pressTest();
  await within(testRow()).findByText("Java is starting…");
  cleanup();
  expect(stopped).toBe(1);
});
