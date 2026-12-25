#!/usr/bin/env bash
# Keeps a session from ending its turn when a story is Done and the next one can begin (user decision, 25 Dec 2026). Claude Code runs
# it whenever a turn is about to end, see .claude/settings.json. The note it looks for is written by the command done of
# trello-backlog.pl and taken away by start. It holds a turn up once per note, so a session with a reason to stop can.
note=${NEXT_STORY_NOTE:-$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-path next-story 2>/dev/null)}
[ -n "$note" ] && [ -f "$note" ] || exit 0
next=$(cat "$note"); rm -f "$note"
{
  echo "A story was finished and the work goes on in the same turn. $next"
  echo "Review the backlog first, then start the story: docs/process/workflow.md, \"Going on\" and \"Review the backlog before each story\"."
  echo "End the turn only for one of the reasons listed there, or when the user asked for something else, and say which it is."
} >&2
exit 2   # Claude Code gives the text to Claude and lets it go on
