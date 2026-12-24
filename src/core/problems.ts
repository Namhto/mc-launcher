import { commands } from "./bindings";

/**
 * Sends every script error that nothing else has handled to the launcher log, which the UI cannot
 * write itself. The returned function stops that.
 */
export function reportProblems(): () => void {
  const onError = (event: ErrorEvent) => report(event.error ?? event.message);
  const onRejection = (event: PromiseRejectionEvent) => report(event.reason);
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);
  return () => {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  };
}

function report(problem: unknown) {
  const text = describe(problem);
  // A report that fails must not become the next problem to report. It is on the console as well.
  commands.reportProblem(text).catch(() => undefined);
}

function describe(problem: unknown): string {
  if (problem instanceof Error) return problem.stack ?? String(problem);
  if (typeof problem === "string") return problem;
  try {
    // An error of the core, for example, is a plain object. `undefined` gives no text of its own.
    return String(JSON.stringify(problem));
  } catch {
    return Object.prototype.toString.call(problem);
  }
}
