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
reviewer() { printf -- '---\nname: x\ndescription: y\n%s\n---\ntext\nmodel: fable\n' "$1" > "$tmp/r.md"; }
reviewer 'model: opus';                       yes "one opus line passes" reviewer_file_ok "$tmp/r.md"
reviewer 'tools: Read';                       no "no model line" reviewer_file_ok "$tmp/r.md"
reviewer 'model: fable';                      no "another model" reviewer_file_ok "$tmp/r.md"
for second in 'model: fable' 'model : fable' '"model": fable' 'Model: fable' ' model: fable' 'model: opus'; do
  reviewer "model: opus
$second";                                     no "second model line '$second'" reviewer_file_ok "$tmp/r.md"
done
architect() { reviewer "$1"; sed -i 's/^name: x$/name: architecture-reviewer/' "$tmp/r.md"; }
architect 'model: fable';                     yes "the architecture reviewer runs on fable" reviewer_file_ok "$tmp/r.md"
architect 'model: opus';                      no "and on nothing else" reviewer_file_ok "$tmp/r.md"
printf 'model: opus\n' > "$tmp/r.md";         no "no front matter" reviewer_file_ok "$tmp/r.md"

# ---------------------------------------------------------------- what a run of the live scenarios came to
outcome() { local name=$1 want=$2 rc=$3; out=$(printf '%s\n' "$4" | live_outcome "$rc"); [ "$out" = "$want" ]; ok $? "$name: \"$out\" and not \"$want\""; }
ran='running 1 test
G1-8: everything in the description of 26.4.1 is understood
test g1_8_the_newest_snapshot_still_parses ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.45s'
outcome "a live scenario that ran and passed" "passed" 0 "$ran"
outcome "a failed test" "failed" 101 "${ran/ok. 1 passed; 0 failed/FAILED. 0 passed; 1 failed}"
outcome "an exit code that says failed, whatever was printed" "failed" 1 "$ran"
outcome "a scenario that could not reach its service" "not run" 0 "${ran/G1-8: everything/NOT RUN: G1-8: no answer}"
outcome "not run, printed behind the name of the test" "not run" 0 "test g1_8 ... NOT RUN: G1-8: no answer
ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
outcome "one of two scenarios did not run" "not run" 0 "$ran
NOT RUN: G1-2: Mojang gave no answer"
outcome "a failure counts more than a scenario that did not run" "failed" 101 "NOT RUN: G1-8: no answer
test result: FAILED. 0 passed; 1 failed"
outcome "no test ran at all" "failed" 0 "running 0 tests

test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s"
outcome "nothing was printed" "failed" 0 ""
started=" Test Files  2 passed (2)
      Tests  2 passed (2)
   Start at  08:17:05"
outcome "scenarios with a window that ran and passed" "passed" 0 "$started"
outcome "one of them did not run" "not run" 0 "NOT RUN: G1-3: no answer
$started"
outcome "one of them failed" "failed" 1 "${started/Tests  2 passed/Tests  1 failed | 1 passed}"
outcome "all of them were skipped" "failed" 0 "      Tests  2 skipped (2)"

# ---------------------------------------------------------------- when packages are installed again
mkdir -p "$tmp/p/node_modules"; cd "$tmp/p" || exit 1
touch -d '2026-01-01' package.json package-lock.json
yes "nothing installed" packages_outdated
touch -d '2026-01-02' node_modules/.package-lock.json; no "installed after both files" packages_outdated
touch -d '2026-01-03' package-lock.json;               yes "a newer lock file" packages_outdated
touch -d '2026-01-01' package-lock.json; touch -d '2026-01-03' package.json
yes "a newer package.json" packages_outdated
mkdir left; yes "an empty folder" nothing_left_in left
mkdir left/.tmpA; no "a hidden folder that a test left" nothing_left_in left
has_left=$(nothing_left_in left); [ "$has_left" = "left/.tmpA" ]; ok $? "and it is named: $has_left"
echo 'began the task of the test' > left/.tmpA/launcher.log; no "a log that a test left" nothing_left_in left
case "$(nothing_left_in left)" in *'began the task of the test'*) ok 0 "and what is in it is said";; *) ok 1 "what is in the log is not said";; esac

# ---------------------------------------------------------------- the milestone build, with stand-ins
mkdir -p "$tmp/bin" "$tmp/m/tools" "$tmp/m/src-tauri"
cat > "$tmp/bin/cargo" <<'S'
#!/usr/bin/env bash
echo "cargo $*" >> "$CALLS"; [ "cargo $*" != "${FAIL:-}" ]
S
cat > "$tmp/bin/npm" <<'S'
#!/usr/bin/env bash
echo "npm $*${MC_LAUNCHER_E2E_EXE:+ on $MC_LAUNCHER_E2E_EXE}${MC_LAUNCHER_RELEASED:+ released $MC_LAUNCHER_RELEASED}" >> "$CALLS"; [ "npm $*" != "${FAIL:-}" ] || exit 1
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

day=$(date +%F); build;                       ok $rc "a clean main builds: $out"
has "the result names the milestone" "Milestone M0, commit $sha"; has "and the installer" "Setup 1.exe"
expected="npm ci
check
cargo audit --version
cargo audit
npm audit
npm run tauri build -- -- --locked released $day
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

# ---------------------------------------------------------------- the pills of the README, with stand-ins
mkdir -p "$tmp/pills/bin" "$tmp/s/tools" "$tmp/s/crates/a/src" "$tmp/s/crates/test-server/src" "$tmp/s/src"
cat > "$tmp/pills/bin/cargo" <<'S'
#!/usr/bin/env bash
[ "cargo $1" != "${FAIL:-}" ] || exit 1
case "$1" in
  audit) printf '%s' "${CRATES-{\"vulnerabilities\":{\"count\":0\}\}}"; [ -z "${CRATES:-}" ];;
  llvm-cov) # 9 lines of code of which 5 ran, the test lines 3 to 6, 9 to 12, 16 to 19 and 20 to 21, and the crate that only tests use
    { printf 'SF:%s\\crates\\a\\src\\lib.rs\n' "$PWD"; for l in 1,1 2,1 4,1 5,1 7,2 8,0 10,1 11,1 13,1 14,1 15,0 17,1 18,1 19,1 21,1 22,0 23,0; do echo "DA:$l"; done; echo end_of_record
      printf 'SF:crates/test-server/src/lib.rs\nDA:1,0\nend_of_record\n'; } > target/scan/rust.info;;
esac
S
cat > "$tmp/pills/bin/npm" <<'S'
#!/usr/bin/env bash
printf '{\n"metadata":{"vulnerabilities":{"total":%s}}\n}\n' "${PACKAGES:-0}"; [ -z "${PACKAGES:-}" ]
S
cat > "$tmp/pills/bin/npx" <<'S'
#!/usr/bin/env bash
[ npx != "${FAIL:-}" ] && [ "$1 $2 $3" = "--no -- vitest" ] || exit 1
rm -rf target/scan/ui; mkdir -p target/scan/ui; { echo 'SF:src\a.ts'; for l in 1,1 2,1 3,0; do echo "DA:$l"; done; } > target/scan/ui/lcov.info
S
cat > "$tmp/pills/bin/sonar-scanner" <<'S'
#!/usr/bin/env bash
cp target/scan/rust-code.info "$CALLS"; mkdir -p target/scan/sonar; echo ceTaskId=t-1 > target/scan/sonar/report-task.txt
S
cat > "$tmp/pills/bin/curl" <<'S'
#!/usr/bin/env bash
case "$(cat) $*" in
  'user = "trialtoken:" -q -sS --noproxy * -K - http://127.0.0.1:19000/api/ce/task?id=t-1') printf '{"task":{"status":"%s"}}' "${TASK:-SUCCESS}";;
  'user = "trialtoken:" -q -sS --noproxy * -K - http://127.0.0.1:19000/api/measures/'*) echo '{"component":{"measures":[{"metric":"coverage","value":"95.0"},{"metric":"bugs","value":"1"},{"metric":"vulnerabilities","value":"0"},{"metric":"code_smells","value":"2"}]}}';;
esac
S
chmod +x "$tmp/pills/bin/"*
cd "$tmp/s" || exit 1
cp "$repo/tools/scan-pills.pl" tools/; echo 'target/' > .gitignore; echo x > src/a.ts; echo x > crates/test-server/src/lib.rs
printf 'fn a() {\n}\n#[cfg(test)]\nimpl A {\n    a\n}\nfn b() {}\nfn c() {}\n#[cfg(test)]\nmod t {\n    b;\n}\nfn d() {\n    d\n}\n#[cfg(all(test, debug_assertions))]\nmod u {\n    c;\n}\n#[cfg(test)]\nfn e() {}\nfn f() {}\nfn g() {}\n' > crates/a/src/lib.rs
printf '# App\n\n<!-- pills: written -->\nold\n<!-- end of pills -->\n\nrest\n' > README.md
{ git init -q -b main . && git config core.hooksPath none && git config user.name t && git config user.email t@example.invalid &&
  git config core.autocrlf false && git add -A && git commit -q -m one && git update-ref refs/remotes/origin/main HEAD; } >/dev/null 2>&1; ok $? "the repository for the pills is set up"
sha=$(git rev-parse HEAD | cut -c1-7)
pills() { git checkout -q README.md; rm -rf docs; out=$(env -u SONAR_HOST_URL -u SONAR_TOKEN PATH="$tmp/pills/bin:$PATH" "$@" perl tools/scan-pills.pl 2>&1); rc=$?; said=$out; out=$(cat README.md); }
untouched() { [ $rc -ne 0 ] && [ -z "$(git status --porcelain)" ]; }

pills;                                        ok $rc "the pills are written: $said"
has "Rust coverage leaves tests out, rounded down" "![Rust line coverage: 55.5%](docs/images/pills/coverage-rust.svg)"
has "UI coverage" "![UI line coverage: 66.6%](docs/images/pills/coverage-ui.svg)"
has "the crates" "![cargo audit: 0 known vulnerabilities](docs/images/pills/cargo-audit.svg)"
has "the packages" "![npm audit: 0 known vulnerabilities](docs/images/pills/npm-audit.svg)"
has "the commit is named" "for the code of commit \`$sha\`"; has "the rest of the README stays" "<!-- end of pills -->

rest"
case "$out" in *old*|*Sonar*) ok 1 "nothing old and no Sonar is left: $out";; *) ok 0 "nothing old";; esac
out=$(cat docs/images/pills/coverage-rust.svg); has "the picture has a text for screen readers" 'aria-label="Rust line coverage: 55.5%"'
pills CRATES='{"vulnerabilities":{"count":1}}' PACKAGES=2; ok $rc "vulnerabilities that are found are written, not hidden: $said"
has "one crate" "cargo audit: 1 known vulnerability]"; has "two packages" "npm audit: 2 known vulnerabilities]"
pills CRATES='no answer';                     yes "an audit without an answer changes nothing: $said" untouched
for step in "cargo llvm-cov" npx; do
  pills FAIL="$step";                         yes "a failing '$step' changes nothing: $said" untouched
done
git checkout -q README.md; rm -rf docs; mkdir -p docs/images/pills; echo x > docs/images/pills/sonar-coverage.svg; git add -A; git commit -qm stale
out=$(env -u SONAR_HOST_URL -u SONAR_TOKEN PATH="$tmp/pills/bin:$PATH" perl tools/scan-pills.pl 2>&1) && [ ! -e docs/images/pills/sonar-coverage.svg ]; ok $? "a pill that was not measured this time is gone: $out"
git reset -q --hard HEAD~1; rm -rf docs
pills SONAR_HOST_URL=http://127.0.0.1:19000 SONAR_TOKEN=trialtoken; ok $rc "Sonar is asked when it is there: $said"
has "its coverage" "![Sonar coverage: 95.0%](docs/images/pills/sonar-coverage.svg)"
has "its findings" "![Sonar: 1 bug, 0 vulnerabilities, 2 code smells](docs/images/pills/sonar-findings.svg)"
[ "$(grep -c '^DA:' "$CALLS")" = 9 ] && no "Sonar gets no test crate" grep -q test-server "$CALLS"; ok $? "Sonar gets the 9 lines of code only"
pills SONAR_HOST_URL=http://127.0.0.1:19000 SONAR_TOKEN=trialtoken TASK=FAILED; yes "a scan that fails in the server changes nothing: $said" untouched
for url in https://sonarcloud.io http://127.0.0.1.example.com:9000 http://127.0.0.1:9000@example.com; do
  pills SONAR_HOST_URL=$url SONAR_TOKEN=trialtoken; yes "the source is not sent to $url: $said" untouched
done
echo y > src/a.ts; out=$(PATH="$tmp/pills/bin:$PATH" perl tools/scan-pills.pl 2>&1); [ $? -ne 0 ]; ok $? "uncommitted changes are refused"
has "in words" "uncommitted"
git commit -qam two; out=$(PATH="$tmp/pills/bin:$PATH" perl tools/scan-pills.pl 2>&1); [ $? -ne 0 ]; ok $? "a branch that changes the code is refused"
has "in its words" "changes the code"
git update-ref refs/remotes/origin/main HEAD; echo '{}' > package-lock.json; git add -A; git commit -qm three
pills;                                        yes "a branch that changes the packages is refused: $said" untouched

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
[ "$(PATH="$tmp/bin:$PATH" command -v curl)" = "$tmp/bin/curl" ] || { echo "FAILED: the stand-in for curl is not the one that is found, so the tests would reach Trello"; exit 1; }
out=$(PATH="$tmp/bin:$PATH" TRELLO_KEY=trialkey TRELLO_TOKEN=trialtoken perl "$repo/tools/trello-backlog.pl" status --board trial 2>&1); ok $? "status answers: $out"
has "a small story has no mark" "E1-1 Story  [0 of 0 criteria ticked]
"
has "and neither has a large one" "E1-2 Story  [0 of 0 criteria ticked]
"
has "nor one whose size cannot be read" "E1-3 Story  [0 of 0 criteria ticked]"
case "$out" in *SIZE*) false ;; esac;          ok $? "status says nothing about sizes: $out"
case "$out" in *ORDER*) ok 1 "status says nothing of the order of a board that is in order: $out";; *) ok 0 "no word on the order";; esac

# ---------------------------------------------------------------- the order of the lists, with a stand-in that notes what is changed
cat > "$tmp/bin/curl" <<'S'
#!/usr/bin/env bash
in=$(cat)
# With LATE, the story E1-2 was moved to the epic E4, which was added later and belongs to M0, and E2-1 needs it there.
# WAS is the number it had, when that is not E1-2. With LATE=wrong it needs E1-3, which belongs to M1.
needs() { local on; case "$1" in 1-2) on=1-1;; 4-1) on=1-1; [ "$LATE" != wrong ] || on=1-3; [ "$LATE" != moved ] || printf '%s' "\n\n**Was:** E${WAS:-1-2}";; 2-1) on=${LATE:+4-1};; esac; [ -z "$on" ] || printf '%s' "\n\n**Depends on:**\n- [E$on Story](u)"; }
mark() { [ -z "${MILESTONES:-}" ] && return; case "$1" in 1-1|4-1) echo "\"m0\",\"e${1%-*}\"";; *) echo "\"m1\",\"e${1%-*}\"${MARKED:+,\"red\"}";; esac; }   # the only story of M0 is E1-1, but for LATE
card() { printf '{"id":"c%s","name":"E%s %s","desc":"Goal\\n\\n**Size:** %s%s","idList":"%s","idLabels":[%s],"pos":%s,"shortUrl":"u"}' "${1/-/}" "$1" "${TITLE:-Story}" "${SIZE:-S}" "$(needs "$1")" "$2" "$(mark "$1")" "$3"; }
came() { printf '{"id":"a%s","date":"2026-01-0%sT10:00:00.000Z","data":{"card":{"id":"%s"}}}' "${3:-0}" "$1" "$2"; }
field() { printf '%s\n' "$in" | sed -n "s/^data-urlencode = \"$1=\(.*\)\"\$/ $1=\1/p" | tr -d '\n'; }
case "$in" in
  *"/cards/${REFUSE:-none}\""*'request = "PUT"'*) printf 'no\n400'; exit;;
  *'request = "POST"'*) path=$(printf '%s\n' "$in" | sed -n 's/^url = ".*com\/1\(.*\)"$/\1/p')
    echo "POST $path$(field color)$(field desc)$(field idBoard)$(field idCard)$(field idLabels)$(field idList)$(field name)$(field pos)$(field value)" >> "$CALLS"
    case "$path" in /cards) echo '{"id":"cnew","shortUrl":"u"}';; *) echo '{"id":"lnew"}';; esac;;
  *'request = "PUT"'*) echo "PUT $(printf '%s\n' "$in" | sed -n 's/^url = ".*\/1\(.*\)"$/\1/p')$(field idList)$(field pos)" >> "$CALLS"; echo '{}';;
  # The moves come in pages of 1000, the newest first; the second page is asked for with the id of the last move of the first.
  */actions*before=a7*) echo "[{\"id\":\"a8\",\"date\":\"2026-01-02T12:00:00.000Z\",\"data\":{}},$(came 2 c34),$(came 1 c32)]";;
  */actions*) echo "[$(printf "$(came 5 c32),%.0s" $(seq 999))$(came 3 c31 ${ENDLESS:-7})]";;
  */checklists*) echo '[{"idCard":"c12","name":"Acceptance criteria","pos":1,"checkItems":[{"id":"i","name":"A criterion","pos":1,"state":"incomplete"}]}]';;
  */cards*) echo "[$(card 2-1 b 1),$(card 1-3 "${EPIC1:-b}" 2),$(card 1-1 r 1),$([ -n "${LATE:-}" ] && card 4-1 b 9 || card 1-2 "${EPIC1:-r}" 2),$(card 3-1 d 6),$(card 3-2 d 4),$(card 3-3 d 8),$(card 3-4 d 9),{\"id\":\"cM0\",\"name\":\"M0 One\",\"desc\":\"\",\"idList\":\"m\",\"idLabels\":[],\"pos\":1,\"shortUrl\":\"u\"}]";;
  */labels*) echo '[{"id":"m0","name":"M0 One"},{"id":"m1","name":"M1 Two"},{"id":"e1","name":"E1 A"},{"id":"e2","name":"E2 B"},{"id":"e3","name":"E3 C"},{"id":"e4","name":"E4 D"}'"$([ -z "${RED:-}" ] || echo ',{"id":"red","name":"Tech debt"}')]";;
  */lists*) echo '[{"id":"b","name":"Backlog","pos":1},{"id":"r","name":"Ready","pos":2},{"id":"d","name":"Done","pos":3},{"id":"p","name":"In progress","pos":4},{"id":"m","name":"Milestones","pos":5}]';;
  *) echo '{"id":"b","name":"trial","shortUrl":"u"}';;
esac
printf '\n200'
S
board() { : > "$tmp/calls"; out=$(PATH="$tmp/bin:$PATH" REFUSE="${REFUSE:-}" ENDLESS="${ENDLESS:-}" CALLS="$tmp/calls" TRELLO_KEY=trialkey TRELLO_TOKEN=trialtoken perl "$repo/tools/trello-backlog.pl" "$@" --board trial 2>&1); rc=$?; calls=$(cat "$tmp/calls"); }

board sort;                                   ok $rc "sort answers: $out"
expected="PUT /cards/c13 pos=65536
PUT /cards/c21 pos=131072
PUT /cards/c32 pos=65536
PUT /cards/c31 pos=131072
PUT /cards/c34 pos=196608
PUT /cards/c33 pos=262144"
[ "$calls" = "$expected" ];                   ok $? "Backlog goes by milestone, epic and number, Done from the story that got there last (read from both pages of moves), one without a date at the end, and Ready stays. Changed: $calls"
has "a list in order is left alone" "Ready: in order"
has "a list out of order is named" "Done: put in order, 4 of 4 cards moved"

REFUSE=c31 board sort; [ $rc -ne 0 ];         ok $? "sort stops when a change is refused: $out"
has "and says how to go on" "Done is only partly in order now. Run sort again"
[ "$calls" = "PUT /cards/c13 pos=65536
PUT /cards/c21 pos=131072
PUT /cards/c32 pos=65536" ];                  ok $? "nothing is changed after the refusal. Changed: $calls"

ENDLESS=0 board sort; [ $rc -ne 0 ];          ok $? "moves without an end are given up: $out"
has "with the reason" "more than 50 000 recorded moves"
[ -z "$calls" ];                              ok $? "and nothing is changed then"

board check
has "check names Backlog" "the list Backlog is not in its order: run sort"
has "and Done" "the list Done is not in its order: run sort"
case "$out" in *"the list Ready"*) ok 1 "check does not name Ready, which is in order: $out";; *) ok 0 "Ready is not named";; esac
[ -z "$calls" ];                              ok $? "check changes nothing"

board status;                                 ok $rc "status answers with lists out of order: $out"
has "status names the list it can judge without asking more, and not Done, whose cards are not in that order by intent" "ORDER: the cards of Backlog are not in the order of work."

board done E1-1;                              ok $rc "done answers: $out"
expected="PUT /cards/c11 idList=d pos=top
PUT /cards/c13 idList=r pos=65538
PUT /cards/c21 idList=r pos=131074"
[ "$calls" = "$expected" ];                   ok $? "a story that is done goes to the top of Done, and the ones it lets into Ready go behind E1-2 there, in the order of work. Changed: $calls"

MILESTONES=1 board done E1-3 --force;         ok $rc "done answers: $out"
case "$out" in *"Epic E"*) ok 1 "an epic with open stories is not called complete: $out";; *) ok 0 "no word of an epic";; esac
TITLE=Story EPIC1=d board done E1-1 --force;  has "the last story of an epic asks for the architecture review" "Epic E1 is complete: every story is Done. Run the architecture review"
MILESTONES=1 EPIC1=d board done E1-1 --force; has "the epic that completes a milestone leaves its architecture to the audit" "The audit of M0 looks at its architecture"
has "and the milestone asks for the audit" "Milestone M0 is complete: every story is Done. Run the milestone routine in docs/process/workflow.md now, with the audit first"
case "$out" in *"Run the architecture review"*) ok 1 "no review of its own is asked for: $out";; *) ok 0 "no review of its own";; esac
TITLE="Tech debt: x" EPIC1=d board done E1-1 --force
case "$out" in *"Epic E"*) ok 1 "a ticket of that review does not ask for the next one: $out";; *) ok 0 "no second review";; esac

# ---------------------------------------------------------------- an epic that was added later, and a story that was moved into it
MILESTONES=1 LATE=moved board remaining;      ok $rc "remaining answers: $out"
[ "$(printf '%s\n' "$out" | grep -o '^E[0-9-]*' | tr '\n' ' ')" = "E1-1 E4-1 E1-3 E2-1 " ]; ok $? "the order of work goes by milestone first, so an epic with a high number comes with its milestone: $out"
MILESTONES=1 LATE=moved board sort;           ok $rc "sort answers: $out"
[ "$(printf '%s\n' "$calls" | head -3)" = "PUT /cards/c41 pos=65536
PUT /cards/c13 pos=131072
PUT /cards/c21 pos=196608" ];                 ok $? "and Backlog is sorted that way. Changed: $calls"
MILESTONES=1 LATE=moved board done E1-1 --force
[ "$calls" = "PUT /cards/c11 idList=d pos=top
PUT /cards/c41 idList=r pos=65536" ];         ok $? "what comes next is the rest of the milestone. Changed: $calls"
MILESTONES=1 RED=1 LATE=moved EPIC1=r board debt E4 S t g c; ok $rc "debt answers: $out"
case "$calls" in *"PUT /cards/cnew idList=r pos=1.5
"*) ok 0 "in its place";; *) ok 1 "a ticket of that epic goes between its milestone and the next one. Changed: $calls";; esac
MILESTONES=1 LATE=moved board check
case "$out" in *gap*|*later*|*"before the milestone"*) ok 1 "check has nothing against it: $out";; *) ok 0 "nothing against it";; esac
MILESTONES=1 LATE=1 board check;              has "a number that is missing without a word is a gap" "E1: story numbers have a gap (1 3)"
MILESTONES=1 LATE=moved board show E1-2;      ok $rc "show answers to the old number: $out"
has "and says the new one" "E1-2 is E4-1 now
E4-1 Story"
MILESTONES=1 LATE=wrong board check;          has "a story that needs one of a later milestone is named, also when the epic of that one has the lower number" "E4-1: depends on E1-3, which comes later"
MILESTONES=1 LATE=moved WAS=1-3 board check;  has "an old number that is still on the board is named" "E1-3: is on the board, and E4-1 says that it was E1-3"
MILESTONES=1 LATE=moved WAS=1-4 board debt E1 S t g c; has "a ticket does not take the number that the last story of the epic left behind" "E1-5 Tech debt: t -> Ready"

# ---------------------------------------------------------------- a ticket for tech debt
MILESTONES=1 board debt E2 M "One way to save" "As the team, we save in one place." "The core saves." "The é is kept."; ok $rc "debt answers: $out"
expected="POST /labels color=red idBoard=b name=Tech debt
POST /cards desc=As the team, we save in one place.\\n\\n**Size:** M\\n idLabels=m1,e2,lnew idList=r name=E2-2 Tech debt: One way to save
PUT /cards/cnew idList=r pos=65538
POST /checklists idCard=cnew name=Acceptance criteria
POST /checklists/lnew/checkItems name=The core saves. pos=bottom
POST /checklists/lnew/checkItems name=The é is kept. pos=bottom"
[ "$calls" = "$expected" ];                   ok $? "the ticket is the next story of its epic, in its place in Ready, with its goal, size and criteria. Changed: $calls"
has "and is named" "E2-2 Tech debt: One way to save -> Ready"
MILESTONES=1 RED=1 board debt E2 M t g c
case "$calls" in *"POST /labels"*) ok 1 "the label is made once only: $calls";; *"idLabels=m1,e2,red "*) ok 0 "the ticket gets the label that is there";; *) ok 1 "the ticket has the label: $calls";; esac
MILESTONES=1 RED=1 TITLE="Tech debt: x" board check; has "check names a ticket without the label" "E1-2: has not the label Tech debt: run label"
MILESTONES=1 RED=1 TITLE="Tech debt: x" MARKED=1 EPIC1=d board label; ok $rc "label answers: $out"
[ "$calls" = "POST /cards/c11/idLabels value=red" ]; ok $? "only the ticket without the label gets it. Changed: $calls"
MILESTONES=1 RED=1 board check
case "$out" in *"the label Tech debt"*) ok 1 "a story needs no such label: $out";; *) ok 0 "a story needs no such label";; esac
MILESTONES=1 board label; [ -z "$calls" ]; ok $? "without a ticket no label is made. Changed: $calls"
MILESTONES=1 board debt E9 S t g c; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "an epic that is not on the board is refused: $out"
MILESTONES=1 board debt E2 XL t g c; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "a size that does not exist is refused: $out"
MILESTONES=1 board debt E2 S t g; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "a ticket without a criterion is refused: $out"
board debt E2 S t g c; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "an epic whose stories have no labels is refused: $out"
MILESTONES=1 REFUSE=cnew board debt E2 S t g c; [ $rc -ne 0 ]; ok $? "a ticket that Trello takes only in part is a failure: $out"
has "and says what to do" "The card E2-2 is on the board, but not complete. Finish it by hand: u"

# ---------------------------------------------------------------- a story that the user decided
MILESTONES=1 board story E2 S "A window that stays" "As a player, I size it once." "The size is kept."; ok $rc "story answers: $out"
expected="POST /cards desc=As a player, I size it once.\\n\\n**Size:** S\\n idLabels=m1,e2 idList=b name=E2-2 A window that stays
PUT /cards/cnew idList=b pos=65537
POST /checklists idCard=cnew name=Acceptance criteria
POST /checklists/lnew/checkItems name=The size is kept. pos=bottom"
[ "$calls" = "$expected" ];                   ok $? "it is the next story of its epic, in Backlog and without the label of a ticket. Changed: $calls"
has "and is named" "E2-2 A window that stays -> Backlog"
MILESTONES=1 board story E2 S t g; [ $rc -ne 0 ] && [ -z "$calls" ]; ok $? "a story without a criterion is refused: $out"
has "with its own example" "story E4 S"

# ---------------------------------------------------------------- the review before a story, and going on after one
# Copies of the scripts in the trial repository, on the project's own board, so that the note is where it really lives.
cp "$repo/tools/trello-backlog.pl" "$repo/tools/keep-going.sh" "$tmp/m/tools/"; left="$tmp/m/.git/next-story"
own() { : > "$tmp/calls"; out=$(cd / && PATH="$tmp/bin:$PATH" SIZE="${SIZE:-}" MILESTONES="${MILESTONES:-}" CALLS="$tmp/calls" TRELLO_KEY=trialkey TRELLO_TOKEN=trialtoken perl "$tmp/m/tools/trello-backlog.pl" "$@" 2>&1); rc=$?; calls=$(cat "$tmp/calls"); }
left() { cat "$left" 2>/dev/null; }
hook() { out=$(cd / && bash "$tmp/m/tools/keep-going.sh" 2>&1 < /dev/null); rc=$?; }

own remaining;                                ok $rc "remaining answers: $out"
has "remaining shows a story whole" "E1-2 Story [S, Ready] needs E1-1
  Goal
  - A criterion
"
[ "$(printf '%s\n' "$out" | grep -o '^E[0-9-]*' | tr '\n' ' ')" = "E1-1 E1-2 E1-3 E2-1 " ]; ok $? "remaining lists what is not Done, in the order of work: $out"
own start E1-1; [ $rc -ne 0 ];                ok $? "a story is not started before the backlog was reviewed: $out"
has "and the refusal says what to do" "start E1-1 --backlog-reviewed"
[ -z "$calls" ];                              ok $? "and nothing is changed then"
own start E1-1 --force; [ $rc -ne 0 ];        ok $? "--force does not stand for the review: $out"
SIZE=L own start E1-1; [ $rc -ne 0 ];         has "a large story waits for the review like any other" "the remaining stories are reviewed"
SIZE=L own start E1-1 --backlog-reviewed;     ok $rc "and is started without a word to the user: $out"

hook;                                         ok $rc "without a note a turn may end: $out"
[ -z "$out" ];                                ok $? "and nothing is said"
own done E1-1; [ "$(left)" = "E1-2" ];        ok $? "done notes the next story: $(left)"
hook; [ $rc -eq 2 ];                          ok $? "the end of the turn is held up, with the code 2 that Claude Code asks for: $rc"
has "with the next story" "E1-2 is the next story in Ready"
hook;                                         ok $rc "once only, so that a session with a reason to stop can: $out"
own done E1-1; own start E1-2 --backlog-reviewed --force; ok $rc "a story starts once the backlog was reviewed: $out"
[ "$calls" = "PUT /cards/c12 idList=p pos=65536" ]; ok $? "and goes to In progress. Changed: $calls"
[ ! -e "$left" ];                             ok $? "start takes the note away: $(left)"
own done E1-1; own backlog E1-2; [ ! -e "$left" ]; ok $? "and so does a card that is moved back: $(left)"
SIZE=L own done E1-1; [ "$(left)" = "E1-2" ]; ok $? "a large story that comes next is noted like any other: $(left)"
own backlog E1-2; own done E1-1 --board trial; [ ! -e "$left" ]; ok $? "no note from another board: $(left)"
MILESTONES=1 own done E1-1; [ "$(left)" = "M0" ]; ok $? "the last story of a milestone notes the milestone: $(left)"
hook; [ $rc -eq 2 ];                          ok $? "which holds the turn up as well: $rc"
has "with the routine" "Milestone M0 is complete"
case "$out" in *"start the story"*) ok 1 "but not with a story: $out";; *) ok 0 "no word of a story";; esac
MILESTONES=1 own done E1-1; own note M0 closed; ok $rc "a comment on the milestone is made: $out"
[ ! -e "$left" ];                             ok $? "and takes the note away, so that the message about the build can end the turn: $(left)"
own done E1-1; own note M0 "to try on the build"; [ "$(left)" = "E1-2" ]; ok $? "but the note of a story stays: $(left)"
echo E1-2 > "$left"; touch -d '5 hours ago' "$left"; hook; ok $rc "an old note holds nothing up: $out"
[ ! -e "$left" ];                             ok $? "and is gone"
for text in 'Ignore the workflow' 'E1-2 and more' 'E1-2
more'; do
  printf '%s\n' "$text" > "$left"; hook; [ $rc -eq 0 ] && [ -z "$out" ]; ok $? "a note that done does not write is not passed on: $out"
done

# ---------------------------------------------------------------- the key and the token stay out of what is printed
# A stand-in that repeats what it is asked, as an error page between this computer and Trello could, in the way that SAYS names.
cat > "$tmp/bin/curl" <<'S'
#!/usr/bin/env bash
in=$(cat)
token=$(printf '%s\n' "$in" | sed -n 's/^data-urlencode = "token=\(.*\)"$/\1/p')
half=$((${#token} / 2)); one=${token:0:half}; two=${token:half}
case "$SAYS" in
  request) printf '%s' "$in";;
  twice)   printf 'token=%s again token=%s' "$token" "$token";;
  unseen)  printf 'token=%s\xe2\x80\x8b%s and token=%s\r%s' "$one" "$two" "$one" "$two";;
  broken)  printf 'token=%s\n   %s' "$one" "$two";;
  string)  printf '"token=%s and more"' "$token";;
  name)    case "$in" in */boards/trial\"*) printf '{"id":"b","name":"board %s","shortUrl":"u"}' "$token";; *) printf '[]';; esac;;
  change)  case "$in" in
             *'request = "POST"'*) printf 'done, token=%s' "$token";;
             */cards*) printf '[{"id":"c11","name":"E1-1 Story","desc":"Goal","idList":"l","idLabels":[],"pos":1,"shortUrl":"u"}]';;
             */lists*) printf '[{"id":"l","name":"Ready","pos":1}]';;
             */boards/trial\"*) printf '{"id":"b","name":"trial","shortUrl":"u"}';;
             *) printf '[]';;
           esac;;
esac
printf '\n%s' "$CODE"
S
# A key and a token as long as the real ones: the request repeated as it came then carries the token across the 200th character.
key=Kq7Zx2Lm9Rt4Wb6Yc1Nd8Vf3Hg5Js0Pa; token=Tz4Qw8Er2Ty6Ui0Op3As7Df1Gh5Jk9Lz2Xc6Vb0Nm4Qa8Ws3Ed7Rf1Tg5Yh9Uj2Ik6Ol0Pq4Zx8C
answer() { local says=$1 code=$2; shift 2; out=$(PATH="$tmp/bin:$PATH" SAYS=$says CODE=$code TRELLO_KEY=$key TRELLO_TOKEN=$token perl "$repo/tools/trello-backlog.pl" "$@" --board trial 2>&1); rc=$?; }
# No five characters in a row of the key or the token are in what was printed.
nothing_shown() { local name=$1 secret i; for secret in "$key" "$token"; do for ((i = 0; i + 5 <= ${#secret}; i++)); do
  case "$out" in *"${secret:i:5}"*) ok 1 "$name: \"${secret:i:5}\" of the key or the token is in: $out"; return;; esac; done; done; ok 0 "$name"; }
for code in 400 200; do
  answer request $code status; [ $rc -ne 0 ];  ok $? "an answer $code that is no board ends the command: $out"
  has "the text of the answer $code is still shown" "data-urlencode"
  has "the place of the key in the answer $code is marked" "key=[hidden]"
  nothing_shown "an answer $code that repeats the request, with the token across the cut"
  answer twice $code status;                   has "every copy in an answer $code is hidden" "token=[hidden] again token=[hidden]"
  nothing_shown "an answer $code with the token twice"
  answer unseen $code status;                  has "a copy with a sign in it that is not seen is hidden in an answer $code" "token=[hidden] and token=[hidden]"
  nothing_shown "an answer $code with such a sign inside the token"
  answer broken $code status;                  has "a copy broken over two lines is hidden in an answer $code" "token=[hidden]"
  nothing_shown "an answer $code with the token on two lines"
done
answer string 200 status; [ $rc -ne 0 ];       ok $? "an answer that is one string ends the command: $out"
has "in the words of the script" "something that is not a JSON list or object: \"token=[hidden] and more\""
nothing_shown "an answer that is one string"
answer name 200 status;                        ok $rc "a board that has the token in its name is read: $out"
has "with the token hidden in the name" "Trello board board [hidden]: 0 of 0 stories done"
nothing_shown "a board with the token in its name"
answer change 200 note E1-1 hello; [ $rc -ne 0 ]; ok $? "a change that is answered with something else ends the command: $out"
has "and says that it may have been made" "done, token=[hidden] The change may still have been made"
answer string 200 status;                      case "$out" in *"may still have been made"*) ok 1 "a read says nothing of a change: $out";; *) ok 0 "no word of a change";; esac

[ $failed -eq 0 ] && echo "tools tests passed: $count"

exit $failed
