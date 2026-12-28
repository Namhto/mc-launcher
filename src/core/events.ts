import { type CoreEvent, events } from "./bindings";

/** What an event of this type carries. Some carry nothing. */
export type EventData<Type extends CoreEvent["type"]> =
  Extract<CoreEvent, { type: Type }> extends { data: infer Carried } ? Carried : undefined;

export interface Subscription {
  /** Resolves once no event is missed any more. Ask the core for the present state after that. */
  ready: Promise<void>;
  stop: () => void;
}

type Subscriber = (event: CoreEvent) => void;

/**
 * The one listener of the page, and whom it tells. The parts of a screen come and go in the middle of a
 * download. A listener for each would still get events from Tauri after it was taken away, and Tauri writes a
 * warning for every one of them.
 */
const subscribers = new Set<Subscriber>();
let listening: ReturnType<typeof events.coreEvent.listen> | undefined;

function listen() {
  if (listening) return listening;
  const mine = events.coreEvent.listen(({ payload }) => {
    // One that is being taken away can still hear something beside the one after it.
    if (listening !== mine) return;
    for (const subscriber of [...subscribers]) subscriber(payload);
  });
  listening = mine;
  return mine;
}

/** Stops listening with the last subscriber. In the app there is always one: the task tray. */
function rest() {
  if (subscribers.size > 0) return;
  void listening?.then((unlisten) => unlisten());
  listening = undefined;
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
  const subscriber: Subscriber = (payload) => {
    if (!active || payload.type !== type) return;
    try {
      handler(("data" in payload ? payload.data : undefined) as EventData<Type>);
    } catch (error) {
      // It would keep the event from whoever comes after this subscriber.
      reportError(error);
    }
  };
  subscribers.add(subscriber);
  return {
    ready: listen().then(() => undefined),
    stop: () => {
      if (!active) return;
      active = false;
      subscribers.delete(subscriber);
      rest();
    },
  };
}
