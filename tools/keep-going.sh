#!/usr/bin/env bash
# Keeps a session from ending its turn when a story is Done and the next one can begin (user decision, 25 Dec 2026). Claude Code runs
# it whenever a turn is about to end, see .claude/settings.json. The note it looks for holds one id: the command done of
# trello-backlog.pl writes it, start takes it away. It holds a turn up once per note, so a session with a reason to stop can.
note=$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-path next-story 2>/dev/null)
[ -n "$note" ] && [ -f "$note" ] || exit 0
next=$(cat "$note"); old=$(find "$note" -mmin +240 2>/dev/null)
rm -f "$note"; [ ! -e "$note" ] || exit 0   # a note that stays would hold up every turn
[ -z "$old" ] || exit 0                     # left by a session that was broken off
if [[ $next =~ ^E[0-9]+-[0-9]+$ ]]; then
  echo "A story was finished, and the work goes on in the same turn. $next is the next story in Ready." >&2
  echo "Review the backlog first, then start the story: docs/process/workflow.md, \"Review the backlog before each story\"." >&2
elif [[ $next =~ ^M[0-9]+$ ]]; then
  echo "Milestone $next is complete. Run \"Closing a milestone\" in docs/process/workflow.md now, in the same turn. Its message to the user then ends the turn." >&2
else exit 0; fi
echo "End the turn before that only for a reason that \"Going on\" in the same document lists, or when the user asked for something else, and say which it is." >&2
exit 2   # Claude Code gives the text to Claude and lets it go on
