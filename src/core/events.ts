import { type CoreEvent, events } from "./bindings";

/** What an event of this type carries. */
type Data<Type extends CoreEvent["type"]> = Extract<CoreEvent, { type: Type }>["data"];

/**
 * Calls the handler for every event of one type that the core sends from now on, until the
 * returned function is called. It fits an effect: `useEffect(() => onCoreEvent("log", add), [])`.
 */
export function onCoreEvent<Type extends CoreEvent["type"]>(
  type: Type,
  handler: (data: Data<Type>) => void,
): () => void {
  let active = true;
  const listening = events.coreEvent.listen(({ payload }) => {
    if (active && payload.type === type) handler(payload.data as Data<Type>);
  });
  return () => {
    active = false;
    void listening.then((stop) => stop());
  };
}
