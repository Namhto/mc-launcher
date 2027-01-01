import type { BackupReason, SavedIn, World, WorldBackup } from "../core/bindings";
import { clock } from "../tasks/format";
import { day } from "../text/day";
import { say } from "../text/say";

const REASONS: Record<BackupReason, (when: string) => string> = {
  player: (when) => say("backups.by-you", { when }),
  beforeDelete: (when) => say("backups.before-delete", { when }),
  beforeRestore: (when) => say("backups.before-restore", { when }),
  beforeOtherVersion: (when) => say("backups.before-other-version", { when }),
  beforeModsGone: (when) => say("backups.before-mods-gone", { when }),
  other: (when) => say("backups.other", { when }),
};

/** The day and the time, because one day can have several backups. */
export const momentOf = ({ made }: WorldBackup) => `${day(made)}, ${clock(made)}`;

/** Why a backup was made, and when. */
export const reasonOf = (backup: WorldBackup) => REASONS[backup.reason](momentOf(backup));

/** Which version saved the world, and what that means for it here. */
export function savedInWords({ version, age }: SavedIn): string {
  const saved = version ? say("instance-worlds.saved-in", { version }) : say(age === "newer" ? "instance-worlds.saved-newer" : "instance-worlds.saved-older");
  if (!age) return saved;
  return `${saved} ${say(age === "newer" ? "instance-worlds.newer" : "instance-worlds.older")}`;
}

/** What tells a world from the others for a screen reader. */
export const calledOf = ({ name, shownFolder }: World, isShared: boolean) => (isShared ? say("instance-worlds.of-two", { name, file: shownFolder }) : name);
