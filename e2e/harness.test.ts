import { execFileSync } from "node:child_process";
import { expect, inject, test } from "vitest";
import { connect, problemsOf, startApp } from "./app";

// A scenario is only worth something when the harness notices what goes wrong. These tests break
// the page of the running app on purpose.

test("a script error and a policy violation are problems, and finish fails on them", async () => {
  const app = await startApp(inject("executable"));
  expect(await problemsOf(app.page)).toEqual([]);

  await app.page.evaluate(() => {
    setTimeout(() => {
      throw new Error("planted late");
    }, 400);
    void Promise.reject(new Error("planted rejection"));
    // The policy refuses this before anything leaves the computer.
    void fetch("http://127.0.0.1:9/").catch(() => undefined);
  });

  const finished = app.finish();
  await expect(finished).rejects.toThrow("planted late");
  await expect(finished).rejects.toThrow("planted rejection");
  await expect(finished).rejects.toThrow("Content Security Policy");
});

test("what went wrong before the harness attached is seen", async () => {
  const app = await startApp(inject("executable"));
  await app.page.evaluate(() => {
    setTimeout(() => {
      throw new Error("planted early");
    });
    console.error("planted message");
  });
  await expect.poll(() => problemsOf(app.page)).toHaveLength(2);

  const attachedLater = await connect(app.debuggingAddress);

  const problems = await problemsOf(attachedLater);
  expect(problems.join("\n")).toContain("planted early");
  expect(problems.join("\n")).toContain("planted message");
});

test("so many messages that early ones may be lost are a problem", async () => {
  const app = await startApp(inject("executable"));

  await app.page.evaluate(() => {
    for (let i = 0; i < 250; i++) console.log(i);
  });

  await expect.poll(() => problemsOf(app.page)).toEqual([expect.stringContaining("may be lost")]);
});

test("a program that ends at once is reported with its code", async () => {
  await expect(startApp(`${process.env.SystemRoot}\\System32\\where.exe`)).rejects.toThrow("ended with code 2");
});

test("the window is not on the desktop of the user, so it cannot take the focus", async () => {
  const app = await startApp(inject("executable"));

  // Windows only shows a program the windows of its own desktop.
  const script = `(Get-Process -Id ${app.pid}).MainWindowHandle`;
  const seenByTheUser = execFileSync("powershell.exe", ["-NoProfile", "-Command", script], {
    encoding: "utf8",
    windowsHide: true,
  });

  expect(seenByTheUser.trim()).toBe("0");
  expect(await app.windowTitle()).toBe("MC Launcher");
});

test("a file that is no program is reported", async () => {
  await expect(startApp(import.meta.filename)).rejects.toThrow("did not run");
});

test("no app is left when the test run is killed", async () => {
  const app = await startApp(inject("executable"));
  if (!app.pid || !app.helperPid) throw new Error("The app has no process id");
  const pid = app.pid;
  const runs = () => {
    try {
      return process.kill(pid, 0); // Signal 0 only asks whether the process is there.
    } catch {
      return false;
    }
  };
  expect(runs()).toBe(true);

  // Node ends the helper together with the test run.
  process.kill(app.helperPid);

  await expect.poll(runs, { timeout: 5_000 }).toBe(false);
  // A question to an app that is gone fails at once instead of waiting for the end of the test.
  await expect(app.windowTitle()).rejects.toThrow();
});
