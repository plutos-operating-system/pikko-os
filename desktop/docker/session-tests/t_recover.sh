#!/usr/bin/env bash
# Session test: the shell keeps its questions and recovers its pages
# (final review I1 and I2), against the real agentd (`--fake-system`).
# - card_survives_dock_recreation: the dock shows its own approval, with
#   the AI chat's approval queued behind it; HEADLESS-2 is made the main
#   display, so the dock page is made again there. Both questions are on
#   the new page, in the same order, and answerable there: Not now on the
#   first brings the chat's up, and Not now answers that one too.
# - web_process_death_recovers: the web process (every page lives in it)
#   is killed while the dock holds the keyboard. The keyboard comes back to
#   the app at once; the menu bar and the dock load again by themselves
#   (a new web process, the same shell), each given its state again: the
#   app in front, and the approval still waiting. Killed again more than
#   10 s later: recovered again. Killed once more within 10 s: the shell
#   exits non-zero, so systemd restarts it (then the safe desktop).
# Read through the AT-SPI tree, as a screen reader would.
# rig_wait takes its command in single quotes on purpose; it is eval'd later.
# shellcheck disable=SC2016
# shellcheck source-path=SCRIPTDIR
set -euo pipefail
cd "$(dirname "$0")/../../.."
# shellcheck source=../rig/rig.sh
. desktop/docker/rig/rig.sh
# shellcheck source=shell.sh
. desktop/docker/session-tests/shell.sh
trap rig_down EXIT

SCHEMA_DIR="$(mktemp -d /tmp/pikko-schemas.XXXXXX)"
glib-compile-schemas --strict --targetdir="$SCHEMA_DIR" "$PWD/desktop/session/data/schemas"
export GSETTINGS_SCHEMA_DIR="$SCHEMA_DIR"
export GSETTINGS_BACKEND=keyfile
TESTAPP="$PWD/desktop/docker/rig/testapp.py"

shell_build
cargo build -q --manifest-path core/Cargo.toml -p agentd
AGENTD_BIN="$PWD/core/target/debug/agentd"
rig_up
export XDG_CONFIG_HOME="$RIG_RUNTIME/config"
export XDG_DATA_HOME="$RIG_RUNTIME/data"
mkdir -p "$XDG_CONFIG_HOME/glib-2.0/settings" "$XDG_DATA_HOME"

rig_spawn "$AGENTD_BIN" --fake-system >"$RIG_OUT/agentd.log" 2>&1
PIKKO_TEST_NO_DISPLAYS=0 PIKKO_TEST_NO_MENUBAR=0 PIKKO_TEST_NO_DOCK=0 shell_start
FIRST_PID="$SHELL_PID"

on() { # KIND: the outputs of the visible surfaces of that kind, sorted
  shell_json "sorted(x['output'] for x in s['surfaces'] if x['kind'] == '$1' and x['visible'])"
}
expect_on() { # KIND WANT WHAT
  local kind="$1" want="$2"
  rig_wait '[ "$(on '"$kind"')" = "$want" ]' 30 || {
    tail -40 "$RIG_OUT/shell.log" >&2
    rig_assert_eq "$(on "$kind")" "$want" "$3"
  }
}
call() { # SURFACE JSON-body -> the Reply
  shell_call_as "$1" "{\"id\":1,\"body\":$2}"
}
err() { json_get "$1" 'j.get("err")'; }
shell_names() {
  rig_atspi_dump | python3 -c '
import json, sys

def walk(n, inside):
    inside = inside or (n["role"] == "application" and "pikko" in n["name"].lower())
    if inside and n["name"]:
        yield n["role"] + ":" + n["name"]
    for c in n.get("children", []):
        yield from walk(c, inside)

print("\n".join(walk(json.load(sys.stdin), False)))'
}
has() { shell_names | grep -q -- "$1"; }
expect() { # PATTERN TIMEOUT WHAT
  if ! rig_wait "has $(printf %q "$1")" "$2"; then
    shell_names >&2 || true
    tail -20 "$RIG_OUT/shell.log" >&2 || true
    rig_assert_eq "missing" "$1" "$3"
  fi
}
APPROVE='^push button:Free up\|^button:Free up'
approve_name() { shell_names | grep -m1 "$APPROVE" | cut -d: -f2-; }
chat_in_front() { has '^landmark:You asked in AI chat'; }
indicator() { shell_json 's["indicator"]'; }
web_pid() { shell_json '" ".join(str(p) for p in s["web_process_pids"])'; }
uptime_s() { cut -d' ' -f1 /proc/uptime; }

expect_on dock "['HEADLESS-1']" "the dock on the one screen"
rig_wait '[ "$(indicator)" = "AI on device" ]' 20 ||
  rig_assert_eq "$(indicator)" "AI on device" "agentd (device only) is up"

# ---------------------------------------- card_survives_dock_recreation
rig_output_add HEADLESS-2
expect_on dialog "['HEADLESS-2']" "the first-plug card on HEADLESS-2"
reply="$(call dialog '{"call":"displays_choose","args":{"head":"HEADLESS-2","choice":"extend"}}')"
rig_assert_eq "$(err "$reply")" None "Extend"
expect_on dock "['HEADLESS-1']" "Extend: the dock stays on the main display"

# The dock's own approval, then the AI chat's, queued behind it.
reply="$(call dock '{"call":"agent_ask","args":{"text":"free up space"}}')"
rig_assert_eq "$(err "$reply")" None "the dock's ask"
expect "$APPROVE" 20 "the dock's own approval"
chat="$(call command_bar '{"call":"agent_ask","args":{"text":"free up space"}}')"
rig_assert_eq "$(json_get "$chat" 'j["ok"]["kind"]')" "needs_approval" "AI chat's ask asks first"
chat_id="$(json_get "$chat" 'j["ok"]["id"]')"
sleep 1
if chat_in_front; then
  rig_assert_eq "in front" "behind" "the chat's approval waits behind the dock's"
fi

# HEADLESS-2 becomes the main display: the dock page is made again there.
reply="$(call dialog '{"call":"displays_make_main","args":{"head":"HEADLESS-2"}}')"
rig_assert_eq "$(err "$reply")" None "HEADLESS-2 is made the main display"
expect_on dock "['HEADLESS-2']" "the dock is made again on HEADLESS-2"
reply="$(call dialog '{"call":"surface_close"}')"
expect "$APPROVE" 20 "card_survives_dock_recreation: the dock's approval is on the new dock"
sleep 1
if chat_in_front; then
  rig_assert_eq "in front" "behind" "the order is kept: the dock's own card first"
fi
# Answerable there (after the new card's buttons arm): Not now on the
# first, then the chat's approval, whose approve button does it.
sleep 1
atspi_press "Not now" || rig_assert_eq "not pressed" "pressed" "Not now on the new dock"
rig_wait chat_in_front 10 || {
  shell_names >&2 || true
  rig_assert_eq "missing" "You asked in AI chat" "the chat's approval comes up on the new dock"
}
expect "$APPROVE" 5 "with agentd's approve button"
# Answered there too: Not now (nothing is cleaned up, so the fake home
# still has something to ask about below).
sleep 1
atspi_press "Not now" || rig_assert_eq "not pressed" "pressed" "Not now on the chat's approval"
rig_wait '! chat_in_front' 10 ||
  rig_assert_eq "still shown" "answered" "card_survives_dock_recreation: the chat's approval is answered on the new dock"
reply="$(call dock "{\"call\":\"agent_approve\",\"args\":{\"id\":\"$chat_id\"}}")"
rig_assert_eq "$(err "$reply")" "You already answered this." "it was answered there, once"
rig_assert_eq "$SHELL_PID" "$FIRST_PID" "the same shell"

# -------------------------------------------- web_process_death_recovers
# An app in front that records what is typed into it.
TYPED="$RIG_RUNTIME/typed.txt"
rig_spawn python3 "$TESTAPP" --record "$TYPED" "Kbd" >"$RIG_OUT/testapp-kbd.log" 2>&1
activated() { shell_json '[t["title"] for t in s["toplevels"] if t["activated"]]'; }
rig_wait '[ "$(activated)" = "['"'"'Kbd'"'"']" ]' 30 ||
  rig_assert_eq "$(activated)" "['Kbd']" "the recording app has the keyboard"
expect '^heading:TestApp$' 20 "the menu bar names the app in front"
# A question waiting on the dock when the pages die.
chat="$(call command_bar '{"call":"agent_ask","args":{"text":"free up space"}}')"
rig_assert_eq "$(json_get "$chat" 'j["ok"]["kind"]')" "needs_approval" "another approval, queued"
# The dock takes the keyboard ("Ask to change"): typing goes there.
reply="$(call menu_bar '{"call":"shell_open","args":{"target":"ask_bar"}}')"
rig_assert_eq "$(err "$reply")" None "the dock takes the keyboard"
sleep 0.5
rig_type q
sleep 0.5
rig_assert_eq "$(cat "$TYPED" 2>/dev/null || true)" "" "while the dock holds the keyboard, the app gets nothing"

one_web() { local p; p="$(web_pid)"; [ -n "$p" ] && [ "$(wc -w <<<"$p")" = 1 ]; }
kill_web() { # -> sets KILLED_AT; the old pid is in OLD_WEB
  rig_wait one_web 10 || rig_assert_eq "$(web_pid)" "one pid" "one web process for every page"
  OLD_WEB="$(web_pid)"
  KILLED_AT="$(uptime_s)"
  kill -KILL "$OLD_WEB"
}
# One web process again, not the one killed (a killed one may linger a
# moment as a zombie).
new_web() { one_web && [ "$(web_pid)" != "$OLD_WEB" ]; }
pages_back() { # WHAT
  rig_wait new_web 20 || rig_assert_eq "$(web_pid)" "a new web process" "$1: the pages load again"
  expect '^heading:TestApp$' 30 "$1: the menu bar is back, with the app in front"
  expect '^button:All apps$\|^push button:All apps$' 30 "$1: the dock is back"
  kill -0 "$SHELL_PID" || rig_assert_eq "exited" "running" "$1: the shell"
  rig_assert_eq "$SHELL_PID" "$FIRST_PID" "$1: the same shell"
}

kill_web
# The keyboard comes back to the app at once.
rig_wait '[ "$(activated)" = "['"'"'Kbd'"'"']" ]' 10 || true
rig_type zz
rig_wait 'grep -q zz "$TYPED"' 10 ||
  rig_assert_eq "$(cat "$TYPED" 2>/dev/null || true)" "zz" "web_process_death_recovers: the keyboard is back with the app"
pages_back "web_process_death_recovers"
rig_wait chat_in_front 20 || {
  shell_names >&2 || true
  rig_assert_eq "missing" "You asked in AI chat" "web_process_death_recovers: the waiting approval is on the dock again"
}
expect "$APPROVE" 10 "with its approve button"
rig_wait '[ "$(indicator)" = "AI on device" ]' 5 ||
  rig_assert_eq "$(indicator)" "AI on device" "the indicator is unchanged"
expect 'AI on device' 10 "the menu bar is given the indicator again"

# A second death more than 10 s after the first: recovered again.
python3 -c 'import sys, time
until = float(sys.argv[1]) + 11
while float(open("/proc/uptime").read().split()[0]) < until:
    time.sleep(0.2)' "$KILLED_AT"
kill_web
# Only the new process is waited for here (the next kill must come within
# 10 s of this one); the pages were checked above.
rig_wait new_web 20 || rig_assert_eq "$(web_pid)" "a new web process" "a death 10 s later: loaded again"
kill -0 "$SHELL_PID" || rig_assert_eq "exited" "running" "a death 10 s later: the shell"

# Another within 10 s of that one: loading again isn't helping, so the
# shell exits with an error (systemd restarts it, then the safe desktop).
rig_assert_eq "$(python3 -c 'import sys; print(float(open("/proc/uptime").read().split()[0]) - float(sys.argv[1]) < 9)' "$KILLED_AT")" \
  True "the third kill comes within 10 s of the second"
kill_web
# Exited (a zombie until reaped, so kill -0 can't tell).
gone() { [ ! -e "/proc/$SHELL_PID" ] || [ "$(awk '{print $3}' "/proc/$SHELL_PID/stat" 2>/dev/null)" = Z ]; }
set +e
rig_wait gone 20
wait "$SHELL_PID"
rc=$?
set -e
[ "$rc" -ne 0 ] && [ "$rc" -ne 127 ] ||
  { tail -20 "$RIG_OUT/shell.log" >&2; rig_assert_eq "$rc" "non-zero" "two deaths within 10 s: the shell exits with an error"; }
grep -q "died again" "$RIG_OUT/shell.log" ||
  rig_assert_eq "no line" "died again" "the shell says why it exits"
echo "t_recover: OK"
