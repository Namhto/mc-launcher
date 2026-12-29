import { expect, inject, test } from "vitest";
import { startApp } from "./app";

test("G0-11 Copy diagnostics on the Settings screen gives the clipboard the text of the core", async () => {
  const app = await startApp(inject("executable"));
  // The clipboard is the one of the user who works on this computer meanwhile, so nothing is written
  // to it. That the page may write to it is asked without doing it.
  await app.page.evaluate(() => {
    const page = window as unknown as { copied: string[] };
    page.copied = [];
    navigator.clipboard.writeText = (text) => {
      page.copied.push(text);
      return Promise.resolve();
    };
  });
  const allowed = await app.page.evaluate(
    async () => (await navigator.permissions.query({ name: "clipboard-write" as PermissionName })).state,
  );
  expect(allowed).toBe("granted");

  await app.page.setViewportSize({ width: 960, height: 600 });
  await app.page.getByRole("link", { name: "Settings" }).click();
  const button = app.page.getByRole("button", { name: "Copy diagnostics" });
  await button.waitFor();
  const before = await button.boundingBox();
  await button.click();
  await app.page.getByText("Copied. You can paste it now.").waitFor();
  expect(await button.boundingBox()).toEqual(before);
  // What it says stands below the button, in the same row, and over no other text.
  const isInItsPlace = await app.page.getByText("Copied. You can paste it now.").evaluate((said) => {
    const [text, row] = [said, said.closest(".row")!].map((part) => part.getBoundingClientRect());
    const button = said.parentElement!.querySelector("button")!.getBoundingClientRect();
    const lines = [...said.closest(".row")!.querySelectorAll(".row-words > *")].flatMap((part) => {
      const words = document.createRange();
      words.selectNodeContents(part);
      return [...words.getClientRects()];
    });
    const isOverWords = lines.some((line) => line.right > text!.left && line.bottom > text!.top && line.top < text!.bottom);
    return text!.top >= button.bottom && text!.bottom <= row!.bottom && !isOverWords;
  });
  expect(isInItsPlace).toBe(true);

  const copied = await app.page.evaluate(() => (window as unknown as { copied: string[] }).copied);
  expect(copied).toEqual([expect.stringMatching(/^MC Launcher \d+\.\d+\.\d+\nWindows .*\nJava: none is installed\n/)]);
  await app.finish();
});
