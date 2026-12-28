import { type CoreEvent, events } from "./bindings";

/** What an event of this type carries. Some carry nothing. */
export type EventData<Type extends CoreEvent["type"]> =
  Extract<CoreEvent, { type: Type }> extends { data: infer Carried } ? Carried : undefined;

export interface Subscription {
  /** Resolves once no event is missed any more. Ask the core for the present state after that. */
  ready: Promise<void>;
  stop: () => void;
}

/**
 * Calls the handler for every event of one type that the core sends, until `stop` is called. An
 * error in the handler is reported like any other script error and does not disturb the other
 * subscribers.
 */
export function onCoreEvent<Type extends CoreEvent["type"]>(
  type: Type,
  handler: (data: EventData<Type>) => void,
): Subscription {
  let active = true;
  const listening = events.coreEvent.listen(({ payload }) => {
    if (!active || payload.type !== type) return;
    try {
      handler(("data" in payload ? payload.data : undefined) as EventData<Type>);
    } catch (error) {
      // Tauri would swallow it, and skip whoever comes after this subscriber.
      reportError(error);
    }
  });
  return {
    ready: listening.then(() => undefined),
    stop: () => {
      active = false;
      void listening.then((unlisten) => unlisten());
    },
  };
}
