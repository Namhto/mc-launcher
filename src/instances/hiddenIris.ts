/** The instances whose player has put away what is said about Iris. It is said again when the launcher has started anew. */
const hidden = new Set<string>();

export const isIrisHidden = (id: string) => hidden.has(id);
export const hideIris = (id: string) => void hidden.add(id);
export const showIris = (id: string) => void hidden.delete(id);
