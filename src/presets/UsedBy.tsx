import type { ReactNode } from "react";
import { Block } from "../instances/Block";
import { MoreMenu } from "../parts/MoreMenu";
import { SHOWN_NAMES } from "../parts/someOf";
import { openHere } from "../shell/openHere";
import { addressOfInstance, goToInstance } from "../shell/route";
import { say } from "../text/say";
import "./usedBy.css";
import { namesOf, type User } from "./whoUses";

/** How many pictures stand in a row of the list. The number beside them counts all. */
const PICTURES = 5;

interface Props {
  /** The instances that the preset was applied to. Nothing while they are not known: then only their place is there. */
  users: User[] | undefined;
}

/** Who uses a preset, in its row of the list. It is part of the row, which leads to the preset. */
export function UsedByCell({ users }: Props) {
  if (!users || users.length === 0) return <div className="used-by-cell">{users && say("presets.unused")}</div>;
  const names = namesOf(users).join(", ");
  const count = say("presets.instances", { count: users.length });
  return (
    <div className="used-by-cell">
      <small>{say("presets.used-by.title")}</small>
      <p>
        <span className="used-by-blocks">
          {users.slice(0, PICTURES).map(({ id, colour }) => (
            <Block key={id} colour={colour} size={20} />
          ))}
        </span>
        {/* Two names have room in a wide row alone. A style shows one of the two. */}
        <span className="used-by-names">{users.length > 2 ? count : names}</span>
        <span className="used-by-count">{users.length > 1 ? count : names}</span>
      </p>
    </div>
  );
}

/** Who uses a preset, in one line below its title. Each of them leads to its screen. */
export function UsedByLine({ users }: Props) {
  // As in a sentence with names: one alone is not left out.
  const shown = users && users.length > SHOWN_NAMES + 1 ? users.slice(0, SHOWN_NAMES) : users;
  const rest = users?.slice(shown?.length) ?? [];
  const content = (): ReactNode => {
    // The place of the line stays, so that nothing below it moves.
    if (!shown) return "\u00a0";
    if (shown.length === 0) return say("presets.unused");
    return (
      <>
        <span>{say("presets.used-by.title")}</span>
        {shown.map(({ id, name, colour }) => (
          <a key={id} href={addressOfInstance(id)} title={name} onClick={openHere}>
            <Block colour={colour} size={20} />
            <span>{name}</span>
          </a>
        ))}
        {rest.length > 0 && (
          <MoreMenu
            words={{ shown: say("presets.used-by.more", { count: rest.length }), read: say("presets.used-by.more-instances", { count: rest.length }) }}
            groups={[rest.map(({ id, name, colour }) => ({ name, picture: <Block colour={colour} size={20} />, onChoose: () => goToInstance(id) }))]}
          />
        )}
      </>
    );
  };
  return <div className="used-by">{content()}</div>;
}
