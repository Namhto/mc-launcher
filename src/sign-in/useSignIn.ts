import { commands, type SignIn } from "../core/bindings";
import { useFromCore } from "../core/useFromCore";

async function signInState(): Promise<SignIn> {
  const answer = await commands.signInState();
  return answer.status === "ok" ? answer.data : { type: "signedOut", problem: answer.error };
}

/** How far the sign-in is, or nothing until the core has said it. */
export const useSignIn = (): SignIn | undefined => useFromCore("signIn", { ask: signInState });
