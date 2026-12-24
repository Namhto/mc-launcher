#!/usr/bin/env bash
# Tests of the scripts in tools/. The local check runs them. Nothing here reaches the network, the board or a real
# build: curl, cargo and npm are stand-ins, and git works in a temporary folder.
#
#   bash tools/test.sh
set -u
cd "$(dirname "$0")/.." || exit 1
repo=$(pwd)
unset $(git rev-parse --local-env-vars)   # git sets these for a hook, and they would point the trial repository at this one
. tools/lib.sh || exit 1
tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$tmp"' EXIT
failed=0; count=0
ok() { count=$((count + 1)); if [ "$1" -ne 0 ]; then failed=1; echo "FAILED: $2"; fi; }
yes() { local name=$1; shift; "$@"; ok $? "$name"; }
no()  { local name=$1; shift; if "$@"; then ok 1 "$name"; else ok 0 "$name"; fi; }
has() { local name=$1 text=$2; case "$out" in *"$text"*) ok 0 "$name";; *) ok 1 "$name: no \"$text\" in: $out";; esac; }

# ---------------------------------------------------------------- the reviewer file rule
reviewer() { printf -- '---\nname: x\ndescription: y\n%s\n---\ntext\nmodel: opus\n' "$1" > "$tmp/r.md"; }
reviewer 'model: fable';                      yes "one fable line passes" reviewer_file_ok "$tmp/r.md"
reviewer 'tools: Read';                       no "no model line" reviewer_file_ok "$tmp/r.md"
reviewer 'model: opus';                       no "another model" reviewer_file_ok "$tmp/r.md"
for second in 'model: opus' 'model : opus' '"model": opus' 'Model: opus' ' model: opus' 'model: fable'; do
  reviewer "model: fable
$second";                                     no "second model line '$second'" reviewer_file_ok "$tmp/r.md"
done
printf 'model: fable\n' > "$tmp/r.md";        no "no front matter" reviewer_file_ok "$tmp/r.md"

# ---------------------------------------------------------------- when packages are installed again
mkdir -p "$tmp/p/node_modules"; cd "$tmp/p" || exit 1
touch -d '2026-01-01' package.json package-lock.json
yes "nothing installed" packages_outdated
touch -d '2026-01-02' node_modules/.package-lock.json; no "installed after both files" packages_outdated
touch -d '2026-01-03' package-lock.json;               yes "a newer lock file" packages_outdated
touch -d '2026-01-01' package-lock.json; touch -d '2026-01-03' package.json
yes "a newer package.json" packages_outdated

# ---------------------------------------------------------------- the milestone build, with stand-ins
mkdir -p "$tmp/bin" "$tmp/m/tools" "$tmp/m/src-tauri"
cat > "$tmp/bin/cargo" <<'S'
#!/usr/bin/env bash
echo "cargo $*" >> "$CALLS"; [ "cargo $*" != "${FAIL:-}" ]
S
cat > "$tmp/bin/npm" <<'S'
#!/usr/bin/env bash
echo "npm $*${MC_LAUNCHER_E2E_EXE:+ on $MC_LAUNCHER_E2E_EXE}" >> "$CALLS"; [ "npm $*" != "${FAIL:-}" ] || exit 1
case "$*" in "run tauri build"*) mkdir -p target/release/bundle/nsis; echo app > target/release/mc-launcher.exe; echo setup > "target/release/bundle/nsis/Setup 1.exe";; esac
S
chmod +x "$tmp/bin/cargo" "$tmp/bin/npm"
cd "$tmp/m" || exit 1
cp "$repo/tools/milestone-build.sh" tools/; echo 'echo check >> "$CALLS"' > tools/check.sh
echo '{}' > package.json; echo '{}' > src-tauri/tauri.conf.json; printf 'target/\nbuilds/\n' > .gitignore
{ git init -q -b main . && git config core.hooksPath none && git config user.name t && git config user.email t@example.invalid &&
  git config core.autocrlf false && git add -A && git commit -q -m one && git init -q --bare "$tmp/o.git" &&
  git remote add origin "$tmp/o.git" && git push -q origin main; } >/dev/null 2>&1; ok $? "the trial repository is set up"
export CALLS="$tmp/calls"
build() { : > "$CALLS"; rm -rf target builds; out=$(env -u MC_LAUNCHER_MICROSOFT_CLIENT_ID -u MC_LAUNCHER_E2E_EXE PATH="$tmp/bin:$PATH" "$@" bash tools/milestone-build.sh M0 2>&1); rc=$?; calls=$(cat "$CALLS"); }
built() { case "$calls" in *"run tauri build"*) return 0;; *) return 1;; esac; }
sha=$(git rev-parse --short HEAD)

build;                                        ok $rc "a clean main builds: $out"
has "the result names the milestone" "Milestone M0, commit $sha"; has "and the installer" "Setup 1.exe"
expected="npm ci
check
cargo audit --version
cargo audit
npm audit
npm run tauri build -- -- --locked
npm run --silent e2e on builds/M0-$sha/mc-launcher.exe"
[ "$calls" = "$expected" ];                   ok $? "the steps run in order, the last on the built file. They were: $calls"
for step in "npm ci" "cargo audit" "npm audit"; do
  build FAIL="$step"; [ $rc -ne 0 ];          ok $? "a failing '$step' stops the build"
  no "nothing is built after a failing '$step'" built
done
build FAIL="npm run --silent e2e"; [ $rc -ne 0 ]; ok $? "failing scenarios fail the milestone build"
has "and say so" "Do not hand it out"
for id in x ""; do
  build MC_LAUNCHER_MICROSOFT_CLIENT_ID="$id"; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "a client ID '$id' in the shell is refused first"
done
touch stray; build; [ $rc -ne 0 ];            ok $? "an untracked file is refused"; rm stray
git switch -q -c other; build; [ $rc -ne 0 ]; ok $? "another branch than main is refused"

# ---------------------------------------------------------------- the size marks of the board status, with a stand-in for Trello
cat > "$tmp/bin/curl" <<'S'
#!/usr/bin/env bash
in=$(cat)
card() { printf '{"name":"E1-%s Story","desc":"Goal\\n\\n**Size:** %s","idList":"l","idLabels":[],"pos":%s,"shortUrl":"u"}' "$1" "$2" "$1"; }
case "$in" in
  */checklists*) echo '[]';;
  */cards*) echo "[$(card 1 S),$(card 2 L),$(card 3 huge)]";;
  */labels*) echo '[]';;
  */lists*) echo '[{"id":"l","name":"Ready","pos":1}]';;
  *) echo '{"id":"b","name":"trial","shortUrl":"u"}';;
esac
printf '\n200'
S
chmod +x "$tmp/bin/curl"
out=$(PATH="$tmp/bin:$PATH" TRELLO_KEY=k TRELLO_TOKEN=t perl "$repo/tools/trello-backlog.pl" status --board trial 2>&1); ok $? "status answers: $out"
has "a small story has no mark" "E1-1 Story  [0 of 0 criteria ticked]
"
has "a large story is marked" "E1-2 Story  [0 of 0 criteria ticked]  SIZE L
"
has "an unreadable size is marked" "E1-3 Story  [0 of 0 criteria ticked]  SIZE UNKNOWN, treated as L"

[ $failed -eq 0 ] && echo "tools tests passed: $count"
exit $failed
