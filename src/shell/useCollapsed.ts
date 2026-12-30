import { commands } from "../core/bindings";
import { makeKept } from "../parts/useKept";

/**
 * Apart from the other settings, because the sidebar is there beside every screen: neither waits for a change of
 * the other, and neither shows why one of the other was refused. The core saves them one after the other.
 */
const { useKept } = makeKept<undefined, boolean, boolean>({
  read: async () => {
    const answer = await commands.settings();
    return { state: answer.status === "ok" && answer.data.settings.collapsedSidebar === true };
  },
  save: async (_, data) => {
    const answer = await commands.changeSetting({ type: "collapsedSidebar", data });
    return answer.status === "ok" ? "" : answer.error.message;
  },
  changed: (_, collapsed) => collapsed,
});

/** Whether the sidebar shows signs alone, once the core has said it, and why the last change was refused. */
export function useCollapsed() {
  const { state: isCollapsed, refused, change } = useKept(undefined);
  return { isCollapsed, refused, change };
}
