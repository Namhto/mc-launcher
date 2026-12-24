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

test("a program that ends at once is reported with its code", async () => {
  await expect(startApp("C:\\Windows\\System32\\where.exe")).rejects.toThrow("ended with code 2");
});
