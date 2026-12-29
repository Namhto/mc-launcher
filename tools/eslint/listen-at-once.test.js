import { Linter } from "eslint";
import { expect, test } from "vitest";
import { listenAtOnce } from "./listen-at-once.js";

/** Whether the rule finds a listener in this code that comes too late. */
function finds(code) {
  const found = new Linter().verify(code, {
    plugins: { launcher: { rules: { "listen-at-once": listenAtOnce } } },
    rules: { "launcher/listen-at-once": "error" },
  });
  expect(found.filter((each) => each.fatal)).toEqual([]);
  return found.length > 0;
}

test.each([
  'useEffect(() => { input.current.addEventListener("change", save); });',
  'useEffect(() => { slider?.addEventListener("change", save); }, []);',
  'React.useEffect(() => { slider.addEventListener("change", save); }, []);',
  'useEffect(function () { slider.addEventListener("change", save); });',
  'useEffect(() => { for (const one of all) one.addEventListener("change", save); });',
  'useEffect(() => { all.forEach((one) => one.addEventListener("change", save)); });',
])("an element that hears nothing at first is found: %s", (code) => expect(finds(code)).toBe(true));

test.each([
  'useLayoutEffect(() => { input.current.addEventListener("change", save); });',
  'useEffect(() => { window.addEventListener("focus", look); }, []);',
  'useEffect(() => { document.addEventListener("keydown", look); }, []);',
  'const listen = (one) => one.addEventListener("change", save);',
  "useEffect(() => { slider.focus(); });",
])("what listens in time is left in peace: %s", (code) => expect(finds(code)).toBe(false));
