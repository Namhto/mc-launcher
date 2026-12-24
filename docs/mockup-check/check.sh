#!/usr/bin/env bash
# Runs the mockup artboards under the real canvas runtime in headless Edge and checks each one.
#
#   bash check.sh <work dir> [Name ...]          e.g.  bash check.sh /c/tmp/mockups Servers Worlds
#
# The work dir holds:
#   project/      the artboards (*.dc.html) and canvas.json, as in the "Minecraft launcher mockups" canvas
#   support.js    the canvas runtime: the file artifact-type/dc-runtime.js of that canvas
#   icons/        optional local copies of the uploaded images, named <asset id>.<ext>
# It builds <work dir>/run and prints one line per artboard. Checked per artboard (see test.js):
# the runtime renders it without a script error, every image loads, every button and field has a name,
# every <details> opens and closes on a click, menus with the same name close each other, an open menu
# stays inside the window, nothing scrolls sideways at 1280px, the content fits the frame height from
# canvas.json, every target is at least 44px, and every linked artboard exists.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
W="$(cd "$1" && pwd)"; shift
EDGE="${EDGE:-$(ls -d "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" "/c/Program Files (x86)/Microsoft/EdgeCore/"*/msedge.exe 2>/dev/null | head -1)}"
[ -x "$EDGE" ] || { echo "Edge not found, set EDGE"; exit 2; }
[ -f "$W/support.js" ] || { echo "missing $W/support.js (the canvas runtime)"; exit 2; }

rm -rf "$W/run" && cp -r "$W/project" "$W/run" && cp "$W/support.js" "$W/run/support.js" && cp "$HERE/test.js" "$W/run/__test.js" || exit 2
REC='<script>window.__errs=[];window.addEventListener("error",function(e){window.__errs.push(String(e.message||e.type)+(e.filename?" at "+String(e.filename).split("/").pop()+":"+e.lineno:""))},true);window.addEventListener("unhandledrejection",function(e){window.__errs.push("rejection: "+String(e.reason))});</script>'
for f in "$W/run/"*.dc.html; do
  REC="$REC" ICONS="$W/icons" perl -0pi -e '
    s{<script src="\./support\.js"></script>}{$ENV{REC}\n<script src="./support.js"></script>} or die "no support tag in $ARGV";
    s{</body>}{<script src="./__test.js"></script>\n</body>} or die "no body end in $ARGV";
    s{/_blob/([0-9a-f]{32})}{ my @m = glob("$ENV{ICONS}/$1.*"); @m ? "../icons/" . (split m{/}, $m[0])[-1] : "/_blob/$1" }ge;' "$f"
done

cd "$W/run" || exit 2
names=("$@"); if [ ${#names[@]} -eq 0 ]; then for f in *.dc.html; do names+=("${f%.dc.html}"); done; fi
pass=0; failn=0
for n in "${names[@]}"; do
  H=$(perl -0ne 'print $1 if /"'"$n"'\.dc\.html": \{[^}]*"h": (\d+)/' canvas.json); H=${H:-800}
  # the window is 30px wider and 95px taller than the page area it gives
  "$EDGE" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
    --allow-file-access-from-files --user-data-dir="$(cygpath -w "$W/edge-profile")" \
    --window-size=1310,$((H+95)) --virtual-time-budget=9000 --dump-dom "file:///$(cygpath -m "$PWD/$n.dc.html")" 2>/dev/null > "__$n.dom"
  res=$(perl -0ne 'print $1 if /<pre id="__result">(.*?)<\/pre>/s' "__$n.dom")
  [ -z "$res" ] && res="FAIL
fail: no result: the page did not run"
  for l in $(printf '%s\n' "$res" | sed -n 's/^links: //p'); do [ -f "$l" ] || res="$(printf '%s\n' "$res" | sed '1s/.*/FAIL/')
fail: link to a missing artboard: $l"; done
  head1=$(printf '%s\n' "$res" | head -1)
  if [ "$head1" = "PASS" ]; then pass=$((pass+1)); else failn=$((failn+1)); fi
  g() { printf '%s\n' "$res" | sed -n "s/^$1: //p"; }
  printf '%-4s %-17s details %s/%s  menus-exclusive %s  buttons %s  images %s  height %s in %s\n' "$head1" "$n" "$(g toggled)" "$(g details)" "$(g exclusive | grep . || echo -)" "$(g buttons)" "$(g images)" "$(g height)" "$(g viewport)"
  printf '%s\n' "$res" | grep -E '^(fail|note): ' | sed 's/^/       /'
  [ -n "${VERBOSE:-}" ] && printf '%s\n' "$res" | grep -E '^(list|links): ' | sed 's/^/       /'
done
echo "RESULT: $pass passed, $failn failed, of ${#names[@]}"
[ "$failn" -eq 0 ]
