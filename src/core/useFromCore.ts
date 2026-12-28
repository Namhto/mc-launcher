import { useEffect, useEffectEvent, useState } from "react";
import type { CoreEvent } from "./bindings";
import { type EventData, onCoreEvent } from "./events";

interface Source<Data, Answer> {
  /** The command that gives the present state. */
  ask: () => Promise<Answer>;
  /** Whether an event is about what this screen shows. Without it every event is. */
  isMine?: (told: Data) => boolean;
  /** What it is about, such as the ID of an instance. For another one the core is asked anew. */
  of?: string;
}

/**
 * The present state of something in the core, for an event that carries the whole of it. It asks the core once
 * no event is missed any more, and what an event tells is newer than that answer. Nothing until one of the two
 * is there.
 */
export function useFromCore<Type extends CoreEvent["type"], Answer = EventData<Type>>(
  type: Type,
  { ask, isMine, of }: Source<EventData<Type>, Answer>,
): EventData<Type> | Answer | undefined {
  const [now, setNow] = useState<EventData<Type> | Answer>();
  const onAsk = useEffectEvent(ask);
  const isWanted = useEffectEvent((told: EventData<Type>) => isMine?.(told) ?? true);
  useEffect(() => {
    let active = true;
    let isTold = false;
    const changed = onCoreEvent(type, (told) => {
      if (!isWanted(told)) return;
      isTold = true;
      setNow(() => told);
    });
    void changed.ready
      .then(() => onAsk())
      .then((answer) => {
        if (active && !isTold) setNow(() => answer);
      });
    return () => {
      active = false;
      changed.stop();
    };
  }, [type, of]);
  return now;
}
