#!/usr/bin/env bash
# Session test: the lock screen's ask without unlocking (SP3 Task 11), against
# the real agentd (`--fake-system`, locked while its `fake-locked` file exists)
# and a mock of the shell's org.pikkoos.ShellLock1 that answers HeldCount with 2.
#   desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_lock_ask
# Needs the prebuilt UI (desktop/docker/ui-run.sh npm run build).
# - `play music` gives Done "Playing."; `free up space` gives "I can do that
#   after you unlock."; neither shows a cloud tag.
# - A timer can be set (the real pikko-ringer keeps it), without its name in
#   the answer. The list of alarms, which has the names, waits for the unlock.
# - The page shows the count sentence and none of a planted notification body.
# - The lock's web process opens no TCP socket.
# rig_wait takes its command in single quotes on purpose; it is eval'd later.
# shellcheck disable=SC2016
# shellcheck source-path=SCRIPTDIR
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 2
# shellcheck source=../rig/rig.sh
. desktop/docker/rig/rig.sh
# shellcheck source=../rig/ringer.sh
. desktop/docker/rig/ringer.sh
# shellcheck source=shell.sh
. desktop/docker/session-tests/shell.sh
# shellcheck source=lock.sh
. desktop/docker/session-tests/lock.sh
trap rig_down EXIT

PLANTED="TOPSECRET-notification-body-4417"

lock_build || exit 1
ringer_build || exit 1
cargo build -q --manifest-path core/Cargo.toml -p agentd || exit 1
AGENTD_BIN="$PWD/core/target/debug/agentd"
lock_passphrase
lock_rig_up

# The shell's side of ShellLock1: a count, and (never asked for) a body.
rig_spawn python3 -m dbusmock --session org.pikkoos.Shell /org/pikkoos/ShellLock1 org.pikkoos.ShellLock1 \
  >"$RIG_OUT/mock-shelllock.log" 2>&1
rig_wait 'rig_bus_has session org.pikkoos.Shell' 10 || rig_assert_eq "no mock" "a ShellLock1 mock" "the mock starts"
gdbus call --session -d org.pikkoos.Shell -o /org/pikkoos/ShellLock1 \
  -m org.freedesktop.DBus.Mock.AddMethods org.pikkoos.ShellLock1 \
  "[('HeldCount', '', 'u', 'ret = 2'), ('HeldBody', '', 's', 'ret = \"$PLANTED\"')]" >/dev/null

ringer_start
rig_spawn "$AGENTD_BIN" --fake-system --ringer >"$RIG_OUT/agentd.log" 2>&1
rig_wait '[ -S "$RIG_RUNTIME/pikko/agentd.sock" ]' 30 || {
  cat "$RIG_OUT/agentd.log" >&2
  rig_assert_eq "no socket" "agentd's socket" "agentd starts"
}
: >"$RIG_RUNTIME/pikko/fake-locked"

lock_start
lock_wait_covered

dom_has() { # TEXT: the page's text holds TEXT
  lock_state | python3 -c 'import json, sys; s = json.load(sys.stdin); sys.exit(0 if sys.argv[1] in s["dom_text"] else 1)' "$1"
}
lock_ask() { # TEXT: the same path as the page's lock_ask call
  python3 - "$1" <<'PY'
import sys

import dbus

bus = dbus.SessionBus()
o = bus.get_object("org.pikkoos.Lock1", "/org/pikkoos/LockTest1")
dbus.Interface(o, "org.pikkoos.LockTest1").Ask(sys.argv[1])
PY
}
reply_is() { # KIND MESSAGE: the newest reply the page was sent
  [ "$(lock_json "s[\"replies\"][-1:] == [{\"kind\": \"$1\", \"message\": \"$2\"}]")" = True ]
}

# --- the count sentence is there, the body is not
if ! rig_wait 'dom_has "2 notifications are waiting."' 30; then
  cat "$LOCK_LOG" >&2
  lock_state >&2
  rig_assert_eq "missing" "2 notifications are waiting." "the lock page shows the held count"
fi
rig_assert_eq "$(dom_has "$PLANTED" && echo yes || echo no)" no "the lock DOM holds no notification body"
rig_assert_eq "$(dom_has "Locked: you can ask for music, alarms and timers here." && echo yes || echo no)" yes "the status line is shown"

# --- play music: allowed while locked
lock_ask "play music"
if ! rig_wait 'reply_is done "Playing."' 30; then
  cat "$LOCK_LOG" >&2
  cat "$RIG_OUT/agentd.log" >&2
  lock_state >&2
  rig_assert_eq "no reply" "Done Playing." "play music works while locked"
fi
rig_wait 'dom_has "Playing."' 10 || rig_assert_eq "not shown" "Playing." "the page shows the reply"

# --- anything else waits for the unlock
lock_ask "free up space"
rig_wait 'reply_is refused "I can do that after you unlock."' 30 ||
  { lock_state >&2; rig_assert_eq "other" "I can do that after you unlock." "free up space is refused while locked"; }
rig_wait 'dom_has "I can do that after you unlock."' 10 || rig_assert_eq "not shown" "the refusal" "the page shows the refusal"

# --- a timer: set, and its name stays with the ringer
lock_ask "set a timer for 10 minutes for Biryani"
rig_wait 'dom_has "10 minute timer. Ready at "' 30 ||
  { lock_state >&2; rig_assert_eq "no timer" "10 minute timer. Ready at …" "a timer is set while locked"; }
rig_assert_eq "$(ringer State | json '[(t["label"], t["name"]) for t in v["timers"]]')" "[('10 minute timer', 'Biryani')]" "the ringer has it"
lock_ask "what alarms do I have"
rig_wait 'reply_is refused "I can do that after you unlock."' 30 ||
  { lock_state >&2; rig_assert_eq "other" "I can do that after you unlock." "nothing is listed while locked"; }
rig_assert_eq "$(lock_json '"Biryani" in str(s)')" False "no name on the lock screen"

# --- no cloud tag, no approval card, no notification body, never unlocked
rig_assert_eq "$(dom_has "cloud" && echo yes || echo no)" no "an ask never shows a cloud tag"
rig_assert_eq "$(dom_has "$PLANTED" && echo yes || echo no)" no "the lock DOM still holds no notification body"
rig_assert_eq "$(lock_json 's["covered"]')" True "still covered"
rig_assert_eq "$(lock_json 'all(c["kind"] in ("working", "done", "refused") for c in s["replies"])')" True "only the three card kinds"

# --- the web process opens no TCP socket
# shellcheck disable=SC2046 # one or more pids
sockets="$(proc_tcp_sockets "$LOCK_PID" $(lock_json '" ".join(map(str, s["web_process_pids"]))'))"
rig_assert_eq "$sockets" "" "no TCP socket belongs to the lock or its web process"
rig_assert_eq "$(lock_json 'len(s["web_process_pids"]) >= 1')" True "the web process was found"
echo "LOCK ASK OK"
