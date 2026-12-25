import { Button } from "../parts/Button";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";

/** Copies the code, for a player who types it on this computer after all. */
export function CopyCode({ code }: { code: string }) {
  const { copy, said } = useCopy(() => code, code);

  return (
    <>
      <Button onClick={copy}>{say("sign-in.copy-code")}</Button>
      <span role="status">{said}</span>
    </>
  );
}
