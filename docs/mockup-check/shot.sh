#!/usr/bin/env bash
# Screenshot of one artboard from <work dir>/run (built by check.sh), with chosen <details> opened.
#   bash shot.sh <work dir> <Name> <out.png> [open: adv | 0,3 | -] [page height]
# "adv" opens every More options section; numbers are positions in the page's list of <details>
# (VERBOSE=1 bash check.sh ... prints that list).
set -u
W="$(cd "$1" && pwd)"; N="$2"; OUT="$3"; OPEN="${4:--}"; H="${5:-800}"
EDGE="${EDGE:-$(ls -d "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" "/c/Program Files (x86)/Microsoft/EdgeCore/"*/msedge.exe 2>/dev/null | head -1)}"
HASH=""; [ "$OPEN" != "-" ] && HASH="#open=$OPEN"
"$EDGE" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
  --allow-file-access-from-files --user-data-dir="$(cygpath -w "$W/edge-profile")" \
  --window-size=1310,$((H+95)) --virtual-time-budget=9000 \
  --screenshot="$(cygpath -w "$OUT")" "file:///$(cygpath -m "$W/run/$N.dc.html")$HASH" >/dev/null 2>&1
ls -la "$OUT" | awk '{print $5, $9}'
