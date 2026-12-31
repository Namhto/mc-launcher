import type { RefObject } from "react";
import type { ModPlan } from "../core/bindings";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { Button } from "../parts/Button";
import { InstallButton } from "../parts/InstallButton";
import { InstallQuestion } from "../parts/InstallQuestion";
import { someOf } from "../parts/someOf";
import { useInstalls } from "../parts/useInstalls";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { say } from "../text/say";
import { ModBrowser } from "./ModBrowser";

interface Props {
  /** The instance that gets the mods. */
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** The mods of Modrinth that have a build for an instance. */
export function AddMods({ id, heading }: Props) {
  const { instance, problem: gone } = useInstance(id, "");
  const installs = useInstalls(id);
  return (
    <>
      <ScreenHead
        name={say("mods.title")}
        line={say("mods.line")}
        from={{ name: instance?.name ?? id, address: addressOfInstance(id, "mods") }}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      />
      <ModBrowser
        instance={id}
        gone={gone}
        there={installs.there}
        standing={(mod) => {
          const install = installs.of(mod.id);
          return {
            problem: install.problem,
            along: install.plan ? alongWith(install.plan) : [],
            button: <InstallButton name={mod.name} install={install} onInstall={() => installs.install(mod.id)} />,
          };
        }}
        none={<Button onClick={() => (window.location.hash = addressOfInstance(id, "mods"))}>{say("mods.to-instance")}</Button>}
        note={say("mods.about-install")}
      />
      {installs.asked && <InstallQuestion key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
    </>
  );
}

/** What comes into the instance with a mod, or nothing. */
function alongWith(plan: ModPlan): string[] {
  const { brings, turnsOn } = plan;
  return [
    ...(brings.length > 0 ? [say("mods.brings", { names: brings.join(", ") })] : []),
    ...(turnsOn.length > 0 ? [say("mods.turns-on", { names: turnsOn.join(", ") })] : []),
    ...(plan.replaces.length > 0 ? [say("mods.replaces", { names: someOf(plan.replaces) })] : []),
  ];
}
