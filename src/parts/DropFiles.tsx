import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { onCoreEvent } from "../core/events";
import "./dropFiles.css";
import { Icon } from "./Icon";

interface Props {
  /** What happens when the player lets go, and with what. */
  title: string;
  line: string;
  /** The app keeps the files. A command of the screen says what they are for. */
  onDrop: () => void;
}

/** Takes files that the player drags onto the window, and says so while they are over it. The mockup is "ImportWorldDrop". */
export function DropFiles({ title, line, onDrop }: Props) {
  const [isOver, setOver] = useState(false);
  const onDropped = useEffectEvent(onDrop);
  useEffect(
    () =>
      onCoreEvent("drag", (drag) => {
        setOver(drag === "over");
        if (drag === "dropped") onDropped();
      }).stop,
    [],
  );
  const area = useRef<HTMLDivElement>(null);
  // Over everything else in the window, the sidebar and an open menu included.
  useLayoutEffect(() => {
    if (isOver) area.current?.showPopover();
  }, [isOver]);
  return (
    isOver && (
      <div ref={area} popover="manual" className="drop-files">
        <div>
          <Icon size={40} strokeWidth={1.8}>
            <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />
          </Icon>
          <p className="drop-files-title">{title}</p>
          <p>{line}</p>
        </div>
      </div>
    )
  );
}
