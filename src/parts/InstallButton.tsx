import { type FocusEvent, useLayoutEffect, useRef } from "react";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { inShort, openTray } from "../tasks/going";
import { say } from "../text/say";
import "./installButton.css";
import type { Install } from "./useInstalls";

interface Props {
  name: string;
  install: Install;
  onInstall: () => void;
  /** Nobody knows at the moment whether it can be installed. */
  isOff?: boolean;
  /** It goes into a preset, which holds no files. */
  isForPreset?: boolean;
  /** It cannot be installed, and this is why. It stands in the place of the button. */
  note?: string;
}

/** The button of a mod. It is one button until the mod is there, so that it keeps the keyboard. */
export function InstallButton({ name, install: { state, task }, onInstall, isOff = false, isForPreset = false, note }: Props) {
  const mark = useRef<HTMLSpanElement>(null);
  /** The button had the keyboard until it went away. What goes away does not say so. */
  const hadKeyboard = useRef(false);
  // It keeps it while the player is in another window, although the browser says the same then.
  const onBlur = ({ currentTarget }: FocusEvent) => void (hadKeyboard.current = document.activeElement === currentTarget);
  const watched = { onFocus: () => void (hadKeyboard.current = true), onBlur };
  const isDone = state === "done" || state === "there";
  const isWord = isDone || note !== undefined;
  useLayoutEffect(() => {
    if (isWord && hadKeyboard.current && document.activeElement === document.body) mark.current?.focus();
    hadKeyboard.current &&= !isWord;
  }, [isWord]);
  if (note !== undefined) {
    return (
      <span ref={mark} tabIndex={-1} className="mod-installed">
        {note}
      </span>
    );
  }
  if (isDone) {
    return (
      // A screen reader says it for the one that the player pressed, and not for each that was there.
      <span ref={mark} tabIndex={-1} role={state === "done" ? "status" : undefined} className="mod-installed">
        <Icon size={16} strokeWidth={3}>
          <path d="m5 12 5 5 9-10" />
        </Icon>
        {say(isForPreset ? "presets.added" : "mods.installed")}
      </span>
    );
  }
  if (state === "none") {
    return (
      <Button {...watched} aria-label={say(isForPreset ? "presets.add-which" : "mods.install-which", { name })} aria-disabled={isOff || undefined} onClick={() => !isOff && onInstall()}>
        <Icon size={16}>
          <path d={isForPreset ? "M12 5v14M5 12h14" : "M12 4v11M7 11l5 5 5-5M5 20h14"} />
        </Icon>
        <span>{say(isForPreset ? "presets.add" : "mods.install")}</span>
      </Button>
    );
  }
  const isCounted = task?.state.type === "running" && task.percent != null;
  const adding = isCounted ? say("task.so-far", { task: say("mods.adding"), percent: task.percent! }) : say("mods.adding");
  const words = !task ? say("mods.looking") : task.state.type === "running" ? adding : inShort(task);
  return (
    <Button
      {...watched}
      progress={task?.percent ?? null}
      aria-label={task ? say("task.open-tray", { task: words, name }) : say("mods.looking-which", { name })}
      onClick={() => task && openTray()}
    >
      <span>{words}</span>
    </Button>
  );
}
