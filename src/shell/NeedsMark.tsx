import { Icon } from "../parts/Icon";

/** On an item of the collapsed sidebar that waits for the player. The words beside the item say why. */
export function NeedsMark() {
  return (
    <span className="needs-mark">
      <Icon size={12} strokeWidth={4}>
        <path d="M12 4v9M12 19v.5" />
      </Icon>
    </span>
  );
}
