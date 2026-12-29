import { useEffect, useRef, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { useCopy } from "../parts/useCopy";
import { Face } from "../shell/Face";
import { goInstead, SIGN_IN } from "../shell/route";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import "./account.css";

/** Who is signed in, and what they can do about it. While nobody is, the sign-in takes its place. */
export function AccountScreen({ signIn }: { signIn: SignIn | undefined }) {
  const isOver = signIn !== undefined && signIn.type !== "signedIn";
  useEffect(() => {
    if (isOver) goInstead(SIGN_IN);
  }, [isOver]);
  return signIn?.type === "signedIn" ? <Account signIn={signIn} /> : null;
}

/** Of a session that was not renewed nobody has to know more than the row says: the launcher tries again. */
function sessionLine(problem: Extract<SignIn, { type: "signedIn" }>["problem"]) {
  switch (problem?.code) {
    case "notRenewed":
      return `${say("account.owns")} ${problem.message}`;
    // The launcher tries again by itself. A sign-out would cost the player single-player.
    case "account":
      return say("account.no-sign-out");
    default:
      return `${say("account.owns")} ${say("account.renews")}`;
  }
}

async function playerId() {
  const answer = await commands.playerId();
  if (answer.status === "error") throw new Error(answer.error.message);
  if (answer.data === null) throw new Error("nobody is signed in");
  return answer.data;
}

function Account({ signIn: { player, problem } }: { signIn: Extract<SignIn, { type: "signedIn" }> }) {
  /** Why the player is still signed in. */
  const [refusal, setRefusal] = useState("");
  const [refreshed, setRefreshed] = useState<"asking" | "done" | "failed">();
  // What came of a refresh is no news any more when the session has changed since.
  const isBehind = problem?.code === "notRenewed" || problem?.code === "account";
  const [wasBehind, setWasBehind] = useState(isBehind);
  if (isBehind !== wasBehind) {
    setWasBehind(isBehind);
    if (refreshed === (isBehind ? "done" : "failed")) setRefreshed(undefined);
  }
  const isAsking = useRef(false);
  const { copy, said } = useCopy(playerId);

  const signOut = async () => {
    setRefusal("");
    const answer = await commands.signOut();
    if (answer.status === "error") setRefusal(answer.error.message);
  };
  const refresh = async () => {
    if (isAsking.current) return;
    isAsking.current = true;
    setRefreshed("asking");
    try {
      const { status } = await commands.refreshProfile();
      setRefreshed(status === "ok" ? "done" : "failed");
    } catch {
      setRefreshed("failed");
    } finally {
      isAsking.current = false;
    }
  };

  const words = { asking: say("account.refreshing"), done: say("account.refreshed"), failed: say("account.not-refreshed") };
  return (
    <>
      <Problem>{refusal || (problem?.code === "notRenewed" ? "" : problem?.message)}</Problem>
      <Rows>
        <Row
          picture={
            <span className="account-face">
              {player.face ? <Face colours={player.face} size={44} /> : <Icon size={26}>{ABOUT.account.drawing}</Icon>}
            </span>
          }
          name={player.name}
          line={say("account.stay")}
        >
          <Button onClick={() => void signOut()}>{say("account.sign-out")}</Button>
        </Row>
        <Row isTall name={say("account.session")} line={sessionLine(problem)}>
          <span role="status">{refreshed && words[refreshed]}</span>
          <Button onClick={() => void refresh()}>{say("account.refresh")}</Button>
        </Row>
        <Row name={say("account.id")} line={say("account.id-line")}>
          <span role="status">{said}</span>
          <Button onClick={copy}>{say("account.copy-id")}</Button>
        </Row>
      </Rows>
    </>
  );
}
