#!/usr/bin/env bash
# Build and start the Chromium (CEF) version on Linux: the engine the packages use.
# (`npm run tauri dev` runs on WebKitGTK, which draws without the GPU on many systems.)
#
#   npm run chromium                 build (release, only what changed) and start
#   npm run chromium -- --no-build   start the last build
set -euo pipefail
cd "$(dirname "$0")/.."

build=1
for a in "$@"; do
  case "$a" in
    --no-build) build=0 ;;
    *) echo "Unknown option '$a'" >&2; exit 2 ;;
  esac
done
[ "$build" = 1 ] && scripts/build-linux.sh none

bin=src-tauri/target/release/recolo-app
[ -x "$bin" ] || { echo "No build at $bin yet: run without --no-build" >&2; exit 1; }
cef=$(find "${XDG_CACHE_HOME:-$HOME/.cache}/tauri-cef" -name libcef.so -printf '%T@ %h\n' 2>/dev/null | sort -nr | head -n 1 | cut -d' ' -f2-)
[ -n "$cef" ] || { echo "libcef.so not found in ~/.cache/tauri-cef: build first" >&2; exit 1; }
exec env LD_LIBRARY_PATH="$cef${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$bin"
