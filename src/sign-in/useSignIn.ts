import { useEffect, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { onCoreEvent } from "../core/events";

/** How far the sign-in is, or nothing until the core has said it. */
export function useSignIn(): SignIn | undefined {
  const [signIn, setSignIn] = useState<SignIn>();

  useEffect(() => {
    let active = true;
    const changed = onCoreEvent("signIn", setSignIn);
    void changed.ready
      .then(() => commands.signInState())
      .then((now) => {
        // An event that came first is the newer word.
        if (active) setSignIn((told) => told ?? now);
      });
    return () => {
      active = false;
      changed.stop();
    };
  }, []);

  return signIn;
}
