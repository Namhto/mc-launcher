import { Linter } from "eslint";
import { expect, test } from "vitest";
import { ownText } from "./own-text.js";

/** Whether the rule finds words for the player in this code. */
function finds(code) {
  const found = new Linter().verify(code, {
    languageOptions: { parserOptions: { ecmaFeatures: { jsx: true } } },
    plugins: { launcher: { rules: { "own-text": ownText } } },
    rules: { "launcher/own-text": "error" },
  });
  expect(found.filter((each) => each.fatal)).toEqual([]);
  return found.length > 0;
}

test.each([
  "<p>Copy diagnostics</p>",
  "<p>copy</p>",
  "<p>{count} failed</p>",
  "<p>{`${count} failed`}</p>",
  '<p>{open && "later"}</p>',
  '<p>{open ? "this" : "that"} {" "}</p>',
  '<main aria-label="tasks" />',
  '<main aria-label={open ? "tasks" : undefined} />',
  '<img alt={"a face"} />',
  "<Button aria-label={`Cancel ${title}`} />",
  '<Group name="Running" />',
  'const SAID = { copied: "Copied. You can paste it now." };',
  'const line = task.stage || "Starting";',
  'const line = "it could not be copied.";',
  "const words = `${tasks} tasks`;",
  'const words = "Stopped at " + time;',
  'const words = "stopped at " + time;',
  '<Group name="A new instance" />',
  '<Group name="OK" />',
  '<Row hint="what this mod does" />',
  '<input type="button" value="Play" />',
  '<textarea defaultValue="type your words here" />',
  'const said = { copied: "A copy is on the clipboard" };',
  'const line = "not signed in";',
  'setLine("0 tasks");',
])("words for the player in the code are found: %s", (code) => expect(finds(code)).toBe(true));

test.each([
  '<p>{say("task.cancel")}</p>',
  '<p>{say("task.stopped-at", { time })} {" "}</p>',
  '<p>{one} · {other}</p>',
  '<main aria-label={say("tasks")} className="task-tray wide" id="Tray" />',
  "<span className={`task-drawing task-drawing-${kind}`} />",
  '<path d="M12 4v11M7 11l5 5 5-5M5 20h14" />',
  '<Icon strokeLinecap="butt" />',
  'import { invoke } from "Some/module";',
  'if (event.key !== "Escape") stop();',
  'switch (key) { case "Enter": press(); }',
  'throw new Error("index.html has no element with the id root");',
  'where.closest("input, textarea");',
  'row.querySelector(`[data-task="${task}"]`);',
  'window.addEventListener("hashchange", moved);',
  'const units = ["size.kb", "size.mb"];',
  'if (["Enter", "Escape"].includes(event.key)) press();',
  '<Button aria-keyshortcuts="Control+K" className="button wide" />',
  '<input type="radio" value="vanilla" />',
  '<p style={{ margin: "0 auto", transition: "opacity 200ms" }} />',
  'const box = "0 0 24 24";',
  'document.addEventListener("DOMContentLoaded", go);',
  'const format = { timeZone: "UTC" };',
])("what is for the program alone is left in peace: %s", (code) => expect(finds(code)).toBe(false));
