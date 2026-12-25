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
