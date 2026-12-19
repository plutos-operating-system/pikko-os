#!/usr/bin/env python3
"""Walks the AT-SPI tree of pikko-shell (Task 31, design 9.2.16).

    python3 desktop/docker/rig/atspi_check.py [--app NAME] [--require ROLE:NAME ...]

Fails (exit 1, one line per problem on stderr) on any focusable node with
an empty name, or with a role outside the set a screen reader handles for
Plutos's surfaces. A node counts when it is focusable and visible (a row
scrolled out of view still counts: Tab reaches it). WebKit's own scroll
pane around each page (unnamed, never shown) is left out by its role. Roles are compared by
AT-SPI's enum, so the check holds whatever names at-spi2-core prints for
them. --require ROLE:NAME (the role as written below, e.g. "push
button:Home", "slider:Sound") also fails unless such a node is there, so a
surface that never came up can't pass. Prints how many nodes and
focusable nodes it read.
"""

import argparse
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

R = Atspi.Role
# The roles a focusable node may have.
ALLOWED = {
    R.PUSH_BUTTON: "push button",
    R.TOGGLE_BUTTON: "toggle button",
    R.MENU_ITEM: "menu item",
    R.MENU: "menu",
    R.ENTRY: "entry",
    R.PASSWORD_TEXT: "password text",
    R.SLIDER: "slider",
    R.LIST_ITEM: "list item",
    R.LIST: "list",
    R.LABEL: "label",
    R.PANEL: "panel",
    R.FRAME: "frame",
    R.STATUS_BAR: "status bar",
    R.ALERT: "alert",
    R.CHECK_BOX: "check box",
    R.RADIO_BUTTON: "radio button",
    R.PAGE_TAB: "page tab",
    R.FILLER: "filler",
    R.SECTION: "section",
    R.LANDMARK: "landmark",
    R.DOCUMENT_WEB: "document web",
    R.HEADING: "heading",
    R.IMAGE: "image",
    # The command bar's field is an ARIA combobox and the menu buttons have
    # aria-haspopup="menu"; WebKitGTK shows both as a combo box (AT-SPI has
    # no menu-button role). Screen readers need that: it says a list or a
    # menu opens from here, and whether it is expanded.
    R.COMBO_BOX: "combo box",
}
MAX_DEPTH, MAX_NODES = 64, 50000


def role_key(role):
    """`Atspi.Role.PUSH_BUTTON` -> "push button" (as written in ALLOWED)."""
    return ALLOWED.get(role) or role.value_nick.replace("-", " ")


def toolkit(acc):
    """The toolkit attribute of `acc` ("" when it can't be read)."""
    try:
        return (acc.get_attributes() or {}).get("toolkit", "")
    except GLib.Error:
        return ""


def walk(acc, path, depth, seen):
    seen["nodes"] += 1
    if depth >= MAX_DEPTH or seen["nodes"] >= MAX_NODES:
        seen["cut"] = True
        return
    yield acc, path
    for i in range(acc.get_child_count()):
        child = acc.get_child_at_index(i)
        if child is not None:
            yield from walk(child, f"{path}/{i}", depth + 1, seen)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--app", default="pikko-shell")
    ap.add_argument("--require", action="append", default=[])
    ap.add_argument(
        "--allow-webkit-input",
        action="store_true",
        help="leave out WebKitGTK's own text-input node (an unnamed, childless 'text' next to the page's "
        "scroll pane in an app window, which collects typed keys for the input method; not page content)",
    )
    args = ap.parse_args()

    desktop = Atspi.get_desktop(0)
    apps = []
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and (app.get_name() or "") == args.app:
            apps.append(app)
    if not apps:
        print(f"atspi_check: no application named {args.app!r} in the AT-SPI tree", file=sys.stderr)
        return 1

    problems, found = [], set()
    seen = {"nodes": 0, "cut": False}
    focusable = 0
    for app in apps:
        for acc, path in walk(app, args.app, 0, seen):
            try:
                role = acc.get_role()
                name = (acc.get_name() or "").strip()
                states = acc.get_state_set()
            except GLib.Error:
                continue  # the node went while it was read
            found.add(f"{role_key(role)}:{name}")
            if not (states.contains(Atspi.StateType.FOCUSABLE) and states.contains(Atspi.StateType.VISIBLE)):
                continue
            if role == R.SCROLL_PANE and toolkit(acc) == "WebKitGTK":
                continue
            # One level deeper in a window that draws its own top.
            if args.allow_webkit_input and role == R.TEXT and not name and acc.get_child_count() == 0 and path.count("/") in (3, 4):
                continue
            focusable += 1
            where = f"{role_key(role)} {name!r} at {path}"
            if not name:
                problems.append(f"focusable node with no name: {where}")
            if role not in ALLOWED:
                problems.append(f"focusable node with role {role_key(role)!r}: {where}")
    if seen["cut"]:
        problems.append(f"the tree was cut at {MAX_DEPTH} levels or {MAX_NODES} nodes")
    for want in args.require:
        if want not in found:
            problems.append(f"no node {want!r}")
    print(f"atspi_check: {seen['nodes']} nodes, {focusable} focusable, {len(problems)} problems")
    for p in problems:
        print(f"atspi_check: {p}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
