import { useEffect, useState } from "react";
import { commands, type ModPlan, type PackKind, type Task } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { isGoing, whyNotBegun } from "../tasks/going";

/** How a mod stands on this screen. "done" came just now, and "there" was in the instance or came with another mod. */
export interface Install {
  state: "none" | "looking" | "going" | "done" | "there";
  /** What comes along, once that is known. */
  plan?: ModPlan;
  /** The task, while it goes on. */
  task?: Task;
  /** What went wrong, or nothing. */
  problem: string;
}

const NOTHING: Install = { state: "none", problem: "" };

/** How packs come into an instance. They bring nothing along to ask about. */
const packs = (kind: PackKind) => ({
  there: (instance: string) => commands.packsThere(instance, kind),
  plan: undefined,
  add: (instance: string, project: string) => commands.installPack(instance, kind, project),
});

/** How each kind comes into an instance, by the work that brings it. */
const WAYS = {
  mods: { there: commands.modsThere, plan: commands.planMod, add: commands.addMod },
  packs: packs("resource"),
  shaders: packs("shader"),
};

/** What a task says about what it adds. */
function told(task: Task): Install {
  if (isGoing(task)) return { state: "going", task, problem: "" };
  if (task.state.type === "finished") return { state: "done", problem: "" };
  return { state: "none", problem: task.state.type === "failed" ? task.state.error.message : "" };
}

/**
 * Installs mods or packs into an instance. A mod whose plan has a problem waits for the word of the player.
 * What has become of each stays here, also when its task is taken out of the tray.
 */
export function useInstalls(instance: string, kind: keyof typeof WAYS = "mods") {
  const way = WAYS[kind];
  const [installs, setInstalls] = useState<Record<string, Install>>({});
  /** Those that are in the instance, once that is known. */
  const [there, setThere] = useState<string[]>();
  /** The mods that the player is asked about, one after another. */
  const [asked, setAsked] = useState<{ mod: string; plan: ModPlan }[]>([]);
  const put = (mod: string, how: Install) => setInstalls((all) => ({ ...all, [mod]: how }));

  useEffect(() => {
    let active = true;
    let looks = 0;
    const look = async () => {
      const mine = ++looks;
      const answer = await WAYS[kind].there(instance);
      if (!active || mine !== looks) return;
      // Without an answer none is marked, and Install says what is wrong.
      if (answer.status === "error") return setThere((before) => before ?? []);
      setThere(answer.data);
      // One that came just now can have been taken away by hand since.
      const isGone = ([mod, { state }]: [string, Install]) => state === "done" && !answer.data.includes(mod);
      setInstalls((all) => Object.fromEntries(Object.entries(all).filter((one) => !isGone(one))));
    };
    const onFocus = () => void look();
    void look();
    // The player can have changed the files by hand.
    window.addEventListener("focus", onFocus);
    const modOf = (task: Task) => (task.instance?.id === instance && task.instance.work === kind ? task.instance.project : null);
    const { ready, stop } = onCoreEvent("task", (task) => {
      // Others may have come with it, also with an update.
      if (task.instance?.id === instance && task.state.type === "finished") void look();
      const mod = modOf(task);
      if (!mod) return;
      const next = told(task);
      setInstalls((all) => ({ ...all, [mod]: next.state === "none" ? next : { ...next, plan: all[mod]?.plan } }));
    });
    // Those that go on since the screen was open before.
    void ready
      .then(() => commands.tasks())
      .then((tasks) => {
        if (!active) return;
        const going = tasks.filter(isGoing).flatMap((task) => {
          const mod = modOf(task);
          return mod ? [[mod, told(task)] as const] : [];
        });
        // An event is newer.
        setInstalls((all) => ({ ...Object.fromEntries(going), ...all }));
      });
    return () => {
      active = false;
      window.removeEventListener("focus", onFocus);
      stop();
    };
  }, [instance, kind]);

  const begin = async (mod: string, plan: ModPlan | undefined, despite: boolean) => {
    // What comes along is on the screen before anything begins.
    put(mod, { state: "looking", plan, problem: "" });
    const refused = whyNotBegun(await way.add(instance, mod, despite));
    if (refused) put(mod, { state: "none", problem: refused });
  };

  const install = async (mod: string) => {
    if (!way.plan) return begin(mod, undefined, false);
    put(mod, { state: "looking", problem: "" });
    const answer = await way.plan(instance, mod);
    if (answer.status === "error") return put(mod, { state: "none", problem: answer.error.message });
    const plan = answer.data;
    // Also when it is there: it may have come as a library, and now the player wants it.
    if (plan.isThere || plan.problems.length === 0) return begin(mod, plan, false);
    setAsked((before) => [...before, { mod, plan }]);
  };

  return {
    there,
    of: (mod: string): Install => {
      const install = installs[mod] ?? NOTHING;
      return install.state === "none" && there?.includes(mod) ? { state: "there", problem: "" } : install;
    },
    install: (mod: string) => void install(mod),
    asked: asked[0],
    /** Whether something is still to be asked, or could be. */
    isAsking: asked.length > 0 || Object.values(installs).some(({ state }) => state === "looking"),
    /** The answer to the question. */
    answer: (goesOn: boolean) => {
      const [first, ...others] = asked;
      setAsked(others);
      if (!first) return;
      if (goesOn) void begin(first.mod, first.plan, true);
      else put(first.mod, NOTHING);
    },
  };
}
