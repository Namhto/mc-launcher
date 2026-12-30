import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { ErrorCode, SignIn } from "../core/bindings";
import { Sidebar } from "./Sidebar";

beforeEach(() => mockIPC(() => [], { shouldMockEvents: true }));

const player = { name: "PixelMarten", face: null };
const because = (code: ErrorCode) => ({ code, message: "Why." });
const sidebar = (signIn: SignIn | undefined, open: "instances" | "settings" = "instances") => (
  <Sidebar open={open} signIn={signIn} isCollapsed={false} onCollapse={() => undefined} refused="" current={null} onTrayGone={() => undefined} />
);

test("the account button says how it stands, and what needs the player stands out", () => {
  const { rerender } = render(sidebar(undefined));
  const line = () => document.querySelector(".sidebar-account-line")!;
  const cases: [SignIn, string, boolean][] = [
    [{ type: "signedIn", player, problem: null }, "Microsoft account", false],
    [{ type: "signedIn", player, problem: because("notRenewed") }, "Microsoft account", false],
    [{ type: "signedIn", player, problem: because("account") }, "Account problem", true],
    [{ type: "signedOut", problem: because("signInOver"), failed: null }, "Sign in again", true],
    [{ type: "signedOut", problem: null, failed: null }, "Not signed in", false],
    [{ type: "signedOut", problem: because("account"), failed: "licence" }, "Not signed in", false],
    [{ type: "askingXbox" }, "Signing in", false],
  ];

  expect(line().textContent).toBe("\u00a0");
  for (const [signIn, words, standsOut] of cases) {
    rerender(sidebar(signIn));
    expect([signIn, line().textContent, line().classList.contains("sidebar-account-needs")]).toEqual([signIn, words, standsOut]);
    // The collapsed sidebar has a mark in the place of those words.
    expect([signIn, document.querySelector(".sidebar-account .needs-mark") !== null]).toEqual([signIn, standsOut]);
  }
});

test("the current item is brought into view when another screen opens", () => {
  const intoView = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
  const { rerender } = render(sidebar(undefined));
  rerender(sidebar(undefined, "settings"));

  const seen = intoView.mock.contexts.map((item) => (item as HTMLElement).textContent);
  intoView.mockRestore();
  expect(seen).toEqual(["Instances", "Settings"]);
  screen.getByRole("link", { name: "Settings", current: "page" });
});
