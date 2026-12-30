import { useEffect, useState } from "react";
import { commands } from "../core/bindings";

/** The names that were found so far, by the ID of the project. A preset that is opened again has them at once. */
let names = new Map<string, string>();

/** The tests begin without any. */
export function forgetModNames() {
  names = new Map();
}

/** What these mods are called at Modrinth, as far as it is known. It is asked again with every other `tries`. */
export function useModNames(projects: string[], tries = 0) {
  const [, setAnswers] = useState(0);
  const question = JSON.stringify(projects.filter((project) => !names.has(project)));
  useEffect(() => {
    const missing = JSON.parse(question) as string[];
    if (missing.length === 0) return;
    let active = true;
    // Without an answer the short name stays, and the next time the screen opens it is asked again.
    void commands.modNames(missing).then((answer) => {
      if (answer.status === "error") return;
      missing.forEach((project, at) => {
        const name = answer.data[at];
        if (name) names.set(project, name);
      });
      if (active) setAnswers((before) => before + 1);
    });
    return () => {
      active = false;
    };
  }, [question, tries]);
  return (project: string) => names.get(project);
}
