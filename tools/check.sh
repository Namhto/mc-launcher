#!/usr/bin/env bash
# The local check. It stands in for a CI service: git runs it before every push (.githooks/pre-push),
# and nothing is merged while it fails.
#
#   bash tools/check.sh          tools and documents, then format, lint and every unit test of the core and the UI
#   bash tools/check.sh --e2e    the same, then the end-to-end gold set (docs/process/e2e-gold-set.md)
#   bash tools/check.sh --live   the same, then the live scenarios of the gold set, which ask the real services
#
# Both can be given. A live scenario that could not reach its service has not run: the check then ends with
# CHECK NOT COMPLETE and the exit code 3, which is neither passed nor failed.
#
# Every part must exist and pass. A missing Cargo.toml or package.json, a Rust workspace with no test, or a UI
# without the lint, typecheck and test scripts fails the check.
# A branch that changes code and adds or changes no test fails too. ALLOW_NO_TESTS=1 turns that one
# failure into a warning; use it only for a change with no logic, and say why in the pull request.
set -u
cd "$(dirname "$0")/.." || exit 1
for d in "$HOME/.cargo/bin" "/c/Program Files/nodejs"; do [ -d "$d" ] && PATH="$PATH:$d"; done
E2E=0; LIVE=0
for arg in "$@"; do
  case "$arg" in --e2e) E2E=1;; --live) LIVE=1;; *) echo "unknown argument: $arg. Use no argument, --e2e or --live."; exit 2;; esac
done
fail=0; not_run=0
. tools/lib.sh || exit 1
step() { printf '\n== %s\n' "$1"; }
bad()  { printf 'FAILED: %s\n' "$1"; fail=1; }

step "Tools and settings"
for f in tools/*.pl; do [ -e "$f" ] || continue; perl -c "$f" >/dev/null 2>&1 || bad "perl syntax: $f"; done
for f in tools/*.sh .githooks/* docs/mockup-check/*.sh; do [ -f "$f" ] || continue; bash -n "$f" 2>/dev/null || bad "shell syntax: $f"; done
if [ -f .claude/settings.json ]; then
  perl -MJSON::PP -e 'local $/; open(my $f, "<", $ARGV[0]) or exit 1; eval { decode_json(<$f>); 1 } or exit 1' .claude/settings.json || bad ".claude/settings.json is not valid JSON"
fi
for f in .claude/agents/*.md; do [ -e "$f" ] || continue
  reviewer_file_ok "$f" || bad "agent file without name and description, or without exactly one model line that says 'model: opus' ('model: fable' for the architecture reviewer): $f"
done
# They take over a minute and use little of the computer, so they run beside what follows. "Tests of the tools" waits for them.
tools_said=$(mktemp) || exit 1
bash tools/test.sh > "$tools_said" 2>&1 & tools_tests=$!
rust_temp=""
trap 'kill $tools_tests 2>/dev/null; rm -rf "$tools_said" ${rust_temp:+"$rust_temp"}' EXIT
echo "tools and settings read"

step "Documents"
# git grep reads the files itself, so no file name ever reaches a program as an argument.
dash=$(LC_ALL=C git grep -n -I -F "$(printf '\342\200\224')" -- '*.md' | cut -d: -f1,2)
if [ -n "$dash" ]; then printf '%s\n' "$dash"; bad "em dashes in documents (the house style uses none)"; else echo "documents read"; fi

CARGO_DIR=""; [ -f src-tauri/Cargo.toml ] && CARGO_DIR=src-tauri; [ -f Cargo.toml ] && CARGO_DIR=.
step "Rust: format, lint, unit tests"
if [ -z "$CARGO_DIR" ]; then bad "no Cargo.toml: the Rust part did not run"; else
  ( cd "$CARGO_DIR" && cargo fmt --all --check ) || bad "cargo fmt: run cargo fmt --all"
  ( cd "$CARGO_DIR" && cargo clippy --locked --workspace --all-targets -- -D warnings ) || bad "cargo clippy"
  # With a temporary folder of their own, whatever is left in it is theirs. A process that goes on shows as well: Windows
  # does not remove the folder of a program that runs.
  rust_temp=$(mktemp -d) || exit 1
  out=$( cd "$CARGO_DIR" && TMP="$rust_temp" TEMP="$rust_temp" TMPDIR="$rust_temp" cargo test --locked --workspace 2>&1 ); rc=$?
  printf '%s\n' "$out" | grep -E '^(test result|error|failures:|---- )|FAILED|panicked' | tail -40
  [ $rc -eq 0 ] || bad "cargo test"
  nothing_left_in "$rust_temp" || bad "a Rust test left this behind: end what it started and drop the core before its folder"
  n=$(printf '%s\n' "$out" | perl -ne '$n += $1 if /^test result: \w+\. (\d+) passed/; END { print $n // 0 }')
  echo "Rust tests passed: $n"
  [ "$n" -gt 0 ] || bad "the Rust workspace has no unit test"
fi

step "UI: lint, types, unit tests"
if [ ! -f package.json ]; then bad "no package.json: the UI part did not run"; else
  if packages_outdated; then npm ci || bad "npm ci"; fi
  for s in lint typecheck test; do
    if perl -MJSON::PP -e 'local $/; open(my $f, "<", "package.json") or exit 1; exit(decode_json(<$f>)->{scripts}{$ARGV[0]} ? 0 : 1)' "$s"; then
      npm run --silent "$s" || bad "npm run $s"
    else bad "package.json has no \"$s\" script"; fi
  done
fi

step "Tests of the tools"
wait $tools_tests || bad "tools/test.sh"
cat "$tools_said"

step "Tests come with the code"
branch=$(git symbolic-ref --short -q HEAD || true)
if [ -z "$branch" ] || [ "$branch" = "main" ] || ! git rev-parse -q --verify origin/main >/dev/null; then echo "skipped: not on a work branch"; else
  base=$(git merge-base origin/main HEAD)
  code=$(git diff --name-only --diff-filter=d "$base" HEAD -- '*.rs' '*.ts' '*.tsx' | grep -v -E '(^|/)(tests?|e2e|__tests__)/|\.(test|spec)\.tsx?$|\.d\.ts$' || true)
  if [ -z "$code" ]; then echo "this branch changes no application code"; else
    tests=$(git diff --name-only -M100% --diff-filter=dr "$base" HEAD | grep -E '(^|/)(tests?|e2e|__tests__)/|\.(test|spec)\.tsx?$' || true)
    # Rust keeps unit tests next to the code. A Rust file counts when the branch added a test attribute to it
    # or changed lines at or below its first #[cfg(test)], not merely because it holds tests.
    # Limits the reviewers cover: a renamed Rust file counts as new, a file that only declares "#[cfg(test)] mod tests;" at its top
    # counts on any change, and a removed assertion counts as a changed test.
    rust_tests=$(printf '%s\n' "$code" | grep '\.rs$' | while IFS= read -r f; do
      [ -f "$f" ] || continue
      first=$(grep -n -m1 -F '#[cfg(test)]' < "$f" | cut -d: -f1)
      git diff -U0 "$base" HEAD -- "$f" | perl -ne 'BEGIN { $first = shift } if (/^@@ -\S+ \+(\d+)(?:,(\d+))? @@/) { my $end = $1 + (defined $2 ? $2 : 1) - 1; $hit = 1 if $first && $end >= $first } $hit = 1 if /^\+.*#\[(cfg\(test\)|test|tokio::test|rstest)/; END { exit($hit ? 0 : 1) }' "${first:-0}" && echo "$f"
    done | wc -l)
    if [ -n "$tests" ] || [ "${rust_tests:-0}" -gt 0 ]; then echo "this branch changes code and tests"
    elif [ "${ALLOW_NO_TESTS:-0}" = "1" ]; then echo "WARNING: this branch changes code and no test (ALLOW_NO_TESTS=1). The pull request must say why."
    else printf '%s\n' "$code" | head -20; bad "this branch changes code but adds or changes no test"; fi
  fi
fi

if [ $E2E -eq 1 ]; then
  step "End-to-end gold set"
  if [ -f package.json ] && perl -MJSON::PP -e 'local $/; open(my $f, "<", "package.json") or exit 1; exit(decode_json(<$f>)->{scripts}{e2e} ? 0 : 1)'; then
    npm run --silent e2e || bad "npm run e2e"
  else bad "package.json has no \"e2e\" script: the gold set did not run"; fi
fi

if [ $LIVE -eq 1 ]; then
  step "Live scenarios: they ask the real services"
  if [ -z "$CARGO_DIR" ]; then bad "no Cargo.toml: the live scenarios did not run"; else
    out=$( cd "$CARGO_DIR" && cargo test --locked -p mc-launcher-core --test live -- --ignored --nocapture 2>&1 ); rc=$?
    printf '%s\n' "$out" | grep -E 'NOT RUN: |^G[0-9]+-[0-9]+: |^test |^(test result|error|failures:|---- )|FAILED|panicked' | tail -40
    case "$(printf '%s\n' "$out" | live_outcome $rc)" in
      passed) echo "the live scenarios passed";;
      "not run") not_run=1;;
      *) bad "the live scenarios";;
    esac
  fi
  # Those that start the game itself, in the app. Colours would be in the way of reading what came of it.
  out=$( NO_COLOR=1 npm run --silent e2e:live 2>&1 ); rc=$?
  printf '%s\n' "$out" | grep -E 'NOT RUN: |^G[0-9]+-[0-9]+: |^ +(Test Files|Tests) |FAIL|Error' | tail -40
  case "$(printf '%s\n' "$out" | live_outcome $rc)" in
    passed) echo "the live scenarios with a window passed";;
    "not run") not_run=1;;
    *) bad "npm run e2e:live";;
  esac
fi

echo
if [ $fail -ne 0 ]; then echo "CHECK FAILED"; exit 1; fi
if [ $not_run -ne 0 ]; then echo "CHECK NOT COMPLETE: a live scenario did not run, because its service gave no answer. Run it again later."; exit 3; fi
echo "CHECK OK"
