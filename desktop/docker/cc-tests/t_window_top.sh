#!/usr/bin/env bash
# CC test: the assistant in a window that draws its own top (Clock's; how it
# looks and works for a person: app-tests/t_window_top.sh). The page gives the
# places of its parts from its own corner, and that isn't the window's. The
# helper reads a window in two ways, the page's own tree and accessibility;
# both must say where a part is on the screen, so that a click there presses
# it, and not a tab or a window button above the page.
#   the_pages_own_tree_is_where_it_is_drawn
#   the_accessibility_read_is_too
#   the_tabs_and_window_buttons_are_in_it
# Clock runs with the test page ("Count N", "Add one") in place of its own.
# rig_wait takes its command in single quotes on purpose; it is eval'd later.
# shellcheck disable=SC2016
# shellcheck source-path=SCRIPTDIR
set -euo pipefail
cd "$(dirname "$0")/../../.."
# shellcheck source=../rig/rig.sh
. desktop/docker/rig/rig.sh
# shellcheck source=../session-tests/shell.sh
. desktop/docker/session-tests/shell.sh
# shellcheck source=../app-tests/apphost.sh
. desktop/docker/app-tests/apphost.sh
# shellcheck source=pap_lib.sh
. desktop/docker/cc-tests/pap_lib.sh

T="$(mktemp -d /tmp/cc-window-top.XXXXXX)"
# shellcheck disable=SC2154
trap 'rc=$?; [ "$rc" -eq 0 ] || tail -n 30 "$T"/*.err "$RIG_OUT/app-clock.log" >&2; rig_down; rm -rf "$T"' EXIT

: "${RIG_LABWC:?run through desktop/docker/cc-tests/run.sh}"

# The page's tree comes over a ring, as for every app; the app runs in
# Clock's unit, as a session runs it (pap_lib.sh).
pap_build "$T/pap"
cargo build -q --manifest-path desktop/Cargo.toml -p rig-probe --bin rig-pointer
app_build
APP_BIN="$(pap_app_bin "$APP_BIN")"
HAND="$PWD/desktop/target/debug/rig-pointer"

export GTK_A11Y=atspi
rig_up --trusted --labwc-config "$PWD/desktop/session/data/labwc"
pap_admin_up
pap_grant org.pikkoos.Clock 7
export XDG_SESSION_TYPE=wayland HOME="$T/home"
mkdir -p "$HOME"
echo '{}' >"$T/guard.json"
app_start clock
rig_wait '[[ "$(app_title)" =~ ^Count\ [0-9]+$ ]]' 30 || rig_assert_eq "$(app_title)" "Count N" "the test page ran"
count() { app_title | sed 's/^Count //'; }

# press PLACE WHAT: a click in the middle of PLACE ("x y w h") adds one.
press() {
  local x y w h before
  read -r x y w h <<<"$1"
  before="$(count)"
  "$HAND" to $((x + w / 2)) $((y + h / 2)) click
  rig_wait '[ "$(count)" = "'$((before + 1))'" ]' 5 ||
    rig_assert_eq "$(count)" $((before + 1)) "a click at $1 presses $2"
}

# ---- the_pages_own_tree_is_where_it_is_drawn
rig_wait '[ "$(pap_hook "pap count" | jq ".live - .shell")" -ge 1 ]' 30 ||
  rig_assert_eq "$(pap_hook "pap count")" "a ring" "Clock's page has a ring"
got_tree() {
  "$DRIVE" --fake-guard "$T/guard.json" pap-dump focused 6000 >"$T/pap.jsonl" 2>"$T/pap.err"
  grep -q "1 window(s) and 0 shell surface(s) have their app's own tree" "$T/pap.err"
}
rig_wait got_tree 20 || rig_assert_eq "$(grep 'pap read' "$T/pap.err")" "the app's own tree" "the page's tree reached the helper"
ADD="$(jq -r '.nodes[]? | select(.name == "Add one") | .bounds | "\(.x | round) \(.y | round) \(.w | round) \(.h | round)"' "$T/pap.jsonl" | head -n 1)"
echo "by the page's own tree: $ADD"
press "$ADD" "Add one, by its own tree"

# ---- the_accessibility_read_is_too
"$DRIVE" --fake-guard "$T/guard.json" '{"op":"elements"}' >"$T/elements.json" 2>"$T/elements.err"
jq -c '.value[] | [.role, .name, .frame.x, .frame.y, .frame.width, .frame.height]' "$T/elements.json"
frame() { # ROLE NAME
  jq -r --arg r "$1" --arg n "$2" '.value[] | select(.role == $r and .name == $n) | .frame
    | "\(.x | round) \(.y | round) \(.width | round) \(.height | round)"' "$T/elements.json"
}
press "$(frame AXButton "Add one")" "Add one, by accessibility"

# ---- the_tabs_and_window_buttons_are_in_it
read -r x y w h <<<"$(frame AXTab Stopwatch)"
"$HAND" to $((x + w / 2)) $((y + h / 2)) click
heard() { app_json 's["event_counts"].get("tab:1", 0)'; }
rig_wait '[ "$(heard)" = 1 ]' 5 || rig_assert_eq "$(heard)" 1 "a click where Stopwatch is tells the page"
read -r x y w h <<<"$(frame AXButton Close)"
"$HAND" to $((x + w / 2)) $((y + h / 2)) click
rig_wait '! kill -0 "$APP_PID"' 10 || rig_assert_eq "running" "gone" "and one where Close is closes the window"

echo "window top OK"
