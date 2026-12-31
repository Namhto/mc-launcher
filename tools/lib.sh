# Rules of the local check that tools/test.sh tests on their own. Sourced, not run.

# A reviewer file has a name, a description and one model line. It says fable for the architecture reviewer, which runs once an epic,
# and opus for all others, which run on every pull request (user decisions).
# Any second line that a YAML reader could take for a model key counts, however it is written.
reviewer_file_ok() {
  perl -0777 -ne '
    my ($fm) = /\A---\r?\n(.*?)^---\s*$/ms;
    my @models = defined $fm ? $fm =~ /^\s*["\x27]?model["\x27]?\s*:/mig : ();
    my $model = defined $fm && $fm =~ /^name: architecture-reviewer\s*$/m ? "fable" : "opus";
    $ok = 1 if @models == 1 && $fm =~ /^name: \S/m && $fm =~ /^description: \S/m && $fm =~ /^model: $model\s*$/m;
    END { exit($ok ? 0 : 1) }' < "$1"
}

# What a run of the live scenarios came to: "passed", "not run" or "failed". They ask the real services, and a scenario
# that could not reach its service prints a line with "NOT RUN: " and ends without a failure. Such a run has not passed
# (docs/process/e2e-gold-set.md). A run in which no test ran has not passed either. $1 is the exit code of the run, and
# what it printed comes on the input: that of cargo, or of Vitest for the scenarios with a window.
live_outcome() {
  local out; out=$(cat)
  if [ "$1" -ne 0 ]; then echo "failed"
  elif printf '%s\n' "$out" | grep -q 'NOT RUN: '; then echo "not run"
  elif printf '%s\n' "$out" | grep -q -E '^test result: ok\. [1-9][0-9]* passed; 0 failed|^ +Tests +[1-9][0-9]* passed'; then echo "passed"
  else echo "failed"; fi
}

# True when the installed packages may not match package.json and its lock file. npm writes the inner lock file
# whenever it installs. npm ci then also fails when package.json asks for something the lock file does not hold.
packages_outdated() {
  local installed=node_modules/.package-lock.json
  [ ! -f "$installed" ] || [ package-lock.json -nt "$installed" ] || [ package.json -nt "$installed" ]
}

# Whether a folder is empty. If not, it says what is in it, and how the text of each log ends, which says whose it was.
nothing_left_in() {
  local left log; left=$(find "$1" -mindepth 1 | head -10); [ -n "$left" ] || return 0
  printf '%s\n' "$left"
  while IFS= read -r log; do printf -- '--- %s\n' "$log"; tail -n 20 "$log"; done < <(find "$1" -type f -name '*.log' | head -3)
  return 1
}
