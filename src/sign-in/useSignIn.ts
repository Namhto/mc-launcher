import { commands, type SignIn } from "../core/bindings";
import { useFromCore } from "../core/useFromCore";

/** How far the sign-in is, or nothing until the core has said it. */
export const useSignIn = (): SignIn | undefined => useFromCore("signIn", { ask: () => commands.signInState() });
