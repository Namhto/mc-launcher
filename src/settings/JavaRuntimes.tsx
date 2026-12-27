import { useEffect, useState } from "react";
import { commands, type JavaRuntime, type Serves } from "../core/bindings";
import { useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import "./javaRuntimes.css";

const versionsOf = (serves: Serves) =>
  ({
    since26_1: say("settings.java.since-26-1"),
    from1_20_5To1_21_11: say("settings.java.from-1-20-5"),
    from1_18To1_20_4: say("settings.java.from-1-18"),
    only1_17: say("settings.java.only-1-17"),
    upTo1_16_5: say("settings.java.up-to-1-16-5"),
    others: say("settings.java.others"),
  })[serves];

/** Which Java each version of the game runs on, and which of them are on this computer. */
export function JavaRuntimes() {
  const [runtimes, setRuntimes] = useState<JavaRuntime[]>([]);
  // A task that ends may have brought a Java. The core numbers the endings.
  const ending = Math.max(0, ...useTasks().map((task) => task.ending ?? 0));

  useEffect(() => {
    let active = true;
    void commands.javaRuntimes().then((runtimes) => {
      if (active) setRuntimes(runtimes);
    });
    return () => {
      active = false;
    };
  }, [ending]);

  if (runtimes.length === 0) return null;

  return (
    <section className="java" aria-labelledby="java">
      <div className="java-head">
        <h2 id="java">{say("settings.java")}</h2>
        <span>{say("settings.java.hint")}</span>
      </div>
      <table aria-labelledby="java">
        <thead>
          <tr>
            <th scope="col">{say("settings.java.runtime")}</th>
            <th scope="col">{say("settings.java.used-for")}</th>
            <th scope="col">{say("settings.java.status")}</th>
          </tr>
        </thead>
        <tbody>
          {runtimes.map(({ version, serves, installed }) => (
            <tr key={`${serves} ${version}`}>
              <th scope="row">{version}</th>
              <td>{versionsOf(serves)}</td>
              {installed ? (
                <td>{say("settings.java.installed")}</td>
              ) : (
                <td className="java-later">{say("settings.java.not-needed")}</td>
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
