import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// Testing Library only cleans up by itself when the test functions are globals, and here they are
// imported. A part of the window that listened to the core stops listening a moment after it was
// taken away, so what stood in for the core is removed only after that moment.
afterEach(async () => {
  cleanup();
  await new Promise((done) => setTimeout(done));
  // The tests of the harness run without a window, and have nothing that stands in for the core.
  if (typeof window !== "undefined") clearMocks();
});

// jsdom has no top layer, and hides what belongs there. Here it is shown in its place on the page.
if (typeof HTMLElement !== "undefined") {
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
    this.querySelector<HTMLElement>("[autofocus], input, button")?.focus();
  };
  HTMLDialogElement.prototype.close = function () {
    this.open = false;
  };
  HTMLElement.prototype.showPopover = function () {
    this.style.display = "block";
  };
  HTMLElement.prototype.scrollIntoView = () => undefined;
  // Nothing has a size here, so nothing changes it. One that watches is told once, as in a browser.
  window.ResizeObserver = class {
    constructor(private readonly onChange: ResizeObserverCallback) {}
    observe = () => this.onChange([], this);
    unobserve = () => undefined;
    disconnect = () => undefined;
  };
  HTMLElement.prototype.hidePopover = function () {
    this.style.display = "";
  };
}
