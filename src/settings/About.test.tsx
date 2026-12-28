import { mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AppInfo, Page } from "../core/bindings";
import { About } from "./About";

let info: AppInfo;
let opened: Page[];
/** What the opening of a page is refused with. */
let refuse: unknown;

/** Fails a command the way Tauri does: with the plain answer, not with an `Error`. */
function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  info = { name: "MC Launcher", version: "1.2.3", released: "2026-12-20" };
  opened = [];
  refuse = undefined;
  mockIPC((command, args) => {
    if (command === "app_info") return info;
    if (refuse) fail(refuse);
    if (command === "open_page") opened.push((args as { page: Page }).page);
    return null;
  });
});

afterEach(() => void vi.unstubAllEnvs());

const rows = () => [...document.querySelectorAll(".row")].map((row) => row.textContent);

test("About names the version and the day it was released, wherever the player lives", async () => {
  // There it is still the evening before.
  vi.stubEnv("TZ", "America/Los_Angeles");
  expect(new Date("2026-12-20").getDate()).toBe(19);
  render(<About />);
  await screen.findByText("1.2.3");

  screen.getByRole("region", { name: "About" });
  expect(rows()).toEqual([
    "Version1.2.3",
    "Release date20 Dec 2026",
    "Websitegithub.com/Namhto/mc-launcher",
    "Found a problem?Report an issue",
    "PrivacyLogs and crash reports stay on this computer.Read more",
  ]);
});

test("a build that is no release says so in place of the day", async () => {
  info.released = null;
  render(<About />);

  await screen.findByText("Not released yet");
});

test("each link has the core open its page", async () => {
  render(<About />);

  for (const name of ["github.com/Namhto/mc-launcher", "Report an issue", "Read more about privacy"]) {
    fireEvent.click(screen.getByRole("link", { name }));
  }

  await expect.poll(() => opened).toEqual(["website", "issues", "privacy"]);
});

test("a browser that does not open is said, until the next try", async () => {
  refuse = { code: "unavailable", message: "MC Launcher could not open your browser." };
  render(<About />);
  // Each row has a place for what went wrong with it.
  const said = () => screen.getAllByRole("alert").map((row) => row.textContent);

  fireEvent.click(screen.getByRole("link", { name: "Report an issue" }));
  await expect.poll(said).toEqual(["", "MC Launcher could not open your browser.", ""]);
  refuse = undefined;
  fireEvent.click(screen.getByRole("link", { name: "Report an issue" }));

  await expect.poll(said).toEqual(["", "", ""]);
  await expect.poll(() => opened).toEqual(["issues"]);
});
