import { useLayoutEffect, useRef } from "react";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { inShort, openTray } from "../tasks/going";
import { say } from "../text/say";
import "./browse.css";
import type { Install } from "./useInstalls";

interface Props {
  name: string;
  install: Install;
  onInstall: () => void;
  /** Why it cannot be installed, in the place of the word on the button. */
  not?: string;
}

/** The button of a mod. It is one button until the mod is there, so that it keeps the keyboard. */
export function InstallButton({ name, install: { state, task }, onInstall, not }: Props) {
  const mark = useRef<HTMLSpanElement>(null);
  const isDone = state === "done" || state === "there";
  useLayoutEffect(() => {
    // The button had the keyboard and is gone.
    if (isDone && document.activeElement === document.body) mark.current?.focus();
  }, [isDone]);
  if (isDone) {
    return (
      // A screen reader says it for the one that the player pressed, and not for each that was there.
      <span ref={mark} tabIndex={-1} role={state === "done" ? "status" : undefined} className="browse-installed">
        <Icon size={16} strokeWidth={3}>
          <path d="m5 12 5 5 9-10" />
        </Icon>
        {say("mods.installed")}
      </span>
    );
  }
  if (not) return <Button aria-disabled="true">{not}</Button>;
  if (state === "none") {
    return (
      <Button aria-label={say("mods.install-which", { name })} onClick={onInstall}>
        <Icon size={16}>
          <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />
        </Icon>
        <span>{say("mods.install")}</span>
      </Button>
    );
  }
  const isCounted = task?.state.type === "running" && task.percent != null;
  const adding = isCounted ? say("task.so-far", { task: say("mods.adding"), percent: task.percent! }) : say("mods.adding");
  const words = !task ? say("mods.looking") : task.state.type === "running" ? adding : inShort(task);
  return (
    <Button
      progress={task?.percent ?? null}
      aria-label={task ? say("task.open-tray", { task: words, name }) : say("mods.looking-which", { name })}
      onClick={() => task && openTray()}
    >
      <span>{words}</span>
    </Button>
  );
}
