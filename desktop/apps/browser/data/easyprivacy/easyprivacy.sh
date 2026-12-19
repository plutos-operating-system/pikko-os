#!/usr/bin/env bash
# EasyPrivacy for Plutos Browser (ADR-0037), as the package build and the
# tests make it:
#   easyprivacy.sh build OUT_DIR
# Downloads the version pinned in ./pin and refuses it unless its sha256 and
# its own "! Version:" line match the pin. Writes OUT_DIR/easyprivacy.txt
# (the list as published) and OUT_DIR/trackers.json (the same rules as WebKit
# reads them, made by pikko-browser-core's examples/tracker-list.rs). The
# browser itself never fetches a list.
# TRACKER_LIST_PROFILE: the cargo profile the converter is built with
# (release, the default, as the packages are; dev in the rig's tests).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../../.." && pwd)"
if [ "${1:-}" != build ] || [ -z "${2:-}" ]; then
  echo "usage: $0 build OUT_DIR" >&2
  exit 2
fi
OUT="$2"
pin() { sed -n "s/^$1=//p" "$HERE/pin"; }
VERSION="$(pin VERSION)"
URL="$(pin URL)"
SHA256="$(pin SHA256)"

mkdir -p "$OUT"
part="$OUT/easyprivacy.txt.part"
curl -fsSL --proto '=https' --tlsv1.2 --retry 5 --retry-all-errors --connect-timeout 30 -o "$part" "$URL"
got="$(sha256sum "$part" | cut -d' ' -f1)"
if [ "$got" != "$SHA256" ]; then
  rm -f "$part"
  echo "easyprivacy: the download's sha256 is $got, not the pinned $SHA256" >&2
  exit 1
fi
grep -qx "! Version: $VERSION" "$part" || {
  rm -f "$part"
  echo "easyprivacy: the download is not version $VERSION" >&2
  exit 1
}
mv "$part" "$OUT/easyprivacy.txt"
cargo run --quiet --locked --profile "${TRACKER_LIST_PROFILE:-release}" --manifest-path "$ROOT/desktop/Cargo.toml" \
  -p pikko-browser-core --example tracker-list -- "$OUT/easyprivacy.txt" "$OUT/trackers.json"
