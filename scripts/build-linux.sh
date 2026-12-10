#!/usr/bin/env bash
# Build Recolo on Linux.
#
#   scripts/build-linux.sh                 .deb on Debian/Ubuntu/Mint, .rpm on Fedora & co, else the tarball
#   scripts/build-linux.sh all             deb, rpm and tarball
#   scripts/build-linux.sh deb rpm ...     any of: deb rpm tarball none
#
# Web engine: Chromium (CEF) by default; add --webkit (or PB_ENGINE=webkit) for
# the WebKitGTK build. WebKitGTK draws without the GPU on many systems (NVIDIA
# on X11 reports no hardware acceleration at all); Chromium uses the GPU. The
# Chromium build needs GTK 4.14+ development files, downloads Chromium (about
# 1 GB, kept in ~/.cache/tauri-cef) and, once, builds Tauri's command line tool
# from the branch with Chromium support into .tools/ (a few minutes).
#
# Every package also holds the `recolo` command and `recolo-mcp` (for Claude).
# Finished files land in release/ with SHA256SUMS. Nothing is installed for you.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd)"

ENGINE="${PB_ENGINE:-chromium}"
rest=()
for a in "$@"; do
  case "$a" in
    --webkit) ENGINE=webkit ;;
    --chromium) ENGINE=chromium ;;
    *) rest+=("$a") ;;
  esac
done
set -- "${rest[@]+"${rest[@]}"}"

# ---------- prerequisites ----------
missing=0
need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "✗ Missing '$1': $2" >&2
    missing=1
  fi
}
need node  "install Node.js 20 or newer"
need npm   "it comes with Node.js"
need cargo "install Rust: curl --proto '=https' --tlsv1.2 https://sh.rustup.rs -sSf | sh"
need pkg-config "install pkg-config"
need cc    "install a C compiler (Debian/Ubuntu: build-essential)"
if command -v pkg-config >/dev/null 2>&1; then
  if [ "$ENGINE" = chromium ]; then libs=(gtk4 gtk+-3.0 librsvg-2.0); else libs=(webkit2gtk-4.1 gtk+-3.0 librsvg-2.0); fi
  for lib in "${libs[@]}"; do
    if ! pkg-config --exists "$lib"; then
      echo "✗ Missing development files for '$lib' (see README: Building)" >&2
      missing=1
    fi
  done
fi
[ "$ENGINE" = chromium ] && need python3 "install Python 3 (it sets up the Chromium build)"
[ "$missing" -eq 0 ] || { echo "Install the missing pieces above, then run this again." >&2; exit 1; }

# ---------- what to build ----------
formats=("$@")
if [ ${#formats[@]} -eq 0 ]; then
  id_like=""
  if [ -r /etc/os-release ]; then . /etc/os-release; id_like="${ID:-} ${ID_LIKE:-}"; fi
  case "$id_like" in
    *debian*|*ubuntu*) formats=(deb) ;;
    *fedora*|*rhel*|*suse*) formats=(rpm) ;;
    *) formats=(tarball) ;;
  esac
  echo "→ Building '${formats[*]}' for this system (pass all, deb, rpm, tarball or none to choose)"
elif [ "${formats[0]}" = all ]; then
  formats=(deb rpm tarball)
fi
bundles=()
for f in "${formats[@]}"; do
  case "$f" in
    deb|rpm) bundles+=("$f") ;;
    tarball|none) ;;
    *) echo "Unknown format '$f'" >&2; exit 2 ;;
  esac
done
# The tarball is put together from the .deb's files (the program plus Chromium).
if [[ " ${formats[*]} " == *" tarball "* ]] && [[ " ${bundles[*]-} " != *" deb "* ]]; then bundles+=(deb); fi

VERSION=$(node -p 'require("./package.json").version')
for f in src-tauri/tauri.conf.json; do
  v=$(node -p "require('./$f').version")
  [ "$v" = "$VERSION" ] || { echo "Version mismatch: package.json $VERSION, $f $v" >&2; exit 1; }
done
case "$(uname -m)" in
  x86_64)  ARCH=x86_64;  DEB_ARCH=amd64; RPM_ARCH=x86_64 ;;
  aarch64) ARCH=aarch64; DEB_ARCH=arm64; RPM_ARCH=aarch64 ;;
  *)       ARCH=$(uname -m); DEB_ARCH=$ARCH; RPM_ARCH=$ARCH ;;
esac

# ---------- build ----------
if [ -f package-lock.json ]; then npm ci; else npm install; fi
echo "→ The recolo command and the MCP server"
cargo build --release --locked -p recolo-cli -p recolo-mcp

if [ "$ENGINE" = chromium ]; then
  echo "→ Web engine: Chromium (pass --webkit for the WebKitGTK build)"
  if pkg-config --exists gtk4 && ! pkg-config --exists gtk4-wayland; then
    echo "→ GTK 4 has no Wayland support here: building for X11 only"
    export SYSTEM_DEPS_GTK4_WAYLAND_NO_PKG_CONFIG=1 SYSTEM_DEPS_GTK4_WAYLAND_LIB=gtk-4
  fi
  python3 scripts/chromium.py apply
  trap 'python3 scripts/chromium.py revert >/dev/null' EXIT
  CEF_REV=$(python3 -c 'import runpy, sys; print(runpy.run_path(sys.argv[1])["REV"])' scripts/chromium.py)
  TOOLS="$ROOT/.tools"
  if [ ! -x "$TOOLS/bin/cargo-tauri" ] || [ "$(cat "$TOOLS/tauri-rev" 2>/dev/null)" != "$CEF_REV" ]; then
    echo "→ Building Tauri's command line tool with Chromium support (once; takes a few minutes)"
    cargo install --locked --force --root "$TOOLS" --git https://github.com/tauri-apps/tauri --rev "$CEF_REV" tauri-cli
    echo "$CEF_REV" > "$TOOLS/tauri-rev"
  fi
  # Chromium itself: fetched by scripts/fetch-cef.py (see there why), which then
  # serves a small index for the build script while the build runs.
  rm -f "$ROOT/.cef-url"
  exec {CEF_IN}> >(python3 scripts/fetch-cef.py serve > "$ROOT/.cef-url")
  CEF_PID=$!
  while [ ! -s "$ROOT/.cef-url" ] && kill -0 "$CEF_PID" 2>/dev/null; do sleep 1; done
  [ -s "$ROOT/.cef-url" ] || { echo "✗ Couldn't get Chromium (CEF)" >&2; exit 1; }
  export CEF_DOWNLOAD_URL="$(cat "$ROOT/.cef-url")"
  rm -f "$ROOT/.cef-url"
  trap 'python3 scripts/chromium.py revert >/dev/null; exec {CEF_IN}>&-; kill "$CEF_PID" 2>/dev/null || true' EXIT
  TAURI=("$TOOLS/bin/cargo-tauri" build --features chromium --ignore-version-mismatches)
else
  echo "→ Web engine: WebKitGTK"
  TAURI=(npx tauri build)
fi
if [ ${#bundles[@]} -gt 0 ]; then
  "${TAURI[@]}" --bundles "$(IFS=,; echo "${bundles[*]}")"
else
  "${TAURI[@]}" --no-bundle
fi

BIN="src-tauri/target/release/recolo-app"
BUNDLE_DIR="src-tauri/target/release/bundle"
OUT="release"
mkdir -p "$OUT"
pick() { local f; f=$(ls -t $1 2>/dev/null | head -n 1 || true); [ -n "$f" ] || { echo "✗ Not found: $1" >&2; exit 1; }; printf '%s' "$f"; }

make_tarball() {
  local name="recolo-${VERSION}-linux-${ARCH}" stage dir
  stage=$(mktemp -d); dir="$stage/$name"
  mkdir -p "$dir/icons" "$dir/bin"
  if [ "$ENGINE" = chromium ]; then
    local deb unpack appdir
    deb=$(pick "$BUNDLE_DIR/deb/*_${VERSION}_*.deb")
    unpack=$(mktemp -d)
    (cd "$unpack" && ar x "$ROOT/$deb" && tar -xf data.tar.*)
    appdir=$(find "$unpack/usr" -name libcef.so -printf '%h\n' | head -n 1)
    [ -n "$appdir" ] && [ -x "$appdir/recolo-app" ] || { echo "✗ Chromium files not found in $deb" >&2; exit 1; }
    mkdir -p "$dir/app"
    cp -a "$appdir/." "$dir/app/"
    rm -rf "$unpack"
    ln -s app/recolo-app "$dir/recolo-app"
  else
    install -m755 "$BIN" "$dir/recolo-app"
  fi
  install -m755 target/release/recolo target/release/recolo-mcp "$dir/bin/"
  install -m755 packaging/linux/install.sh "$dir/install.sh"
  install -m644 packaging/linux/recolo.desktop "$dir/recolo.desktop"
  for s in 32 128; do install -m644 "src-tauri/icons/${s}x${s}.png" "$dir/icons/${s}x${s}.png"; done
  install -m644 src-tauri/icons/128x128@2x.png "$dir/icons/256x256.png"
  install -m644 src-tauri/icons/icon.png "$dir/icons/512x512.png"
  # xz: about a quarter smaller than gzip for the Chromium files (#17).
  tar -C "$stage" --owner=0 --group=0 -cf - "$name" | xz -T0 -6 > "$OUT/$name.tar.xz"
  rm -rf "$stage"
}

# Tauri packs the .deb with gzip; xz makes it about a quarter smaller (146 → 109 MB for 0.1.0, #17).
# dpkg on every supported distribution reads xz.
repack_deb() {
  local tmp
  tmp=$(mktemp -d)
  dpkg-deb -R "$1" "$tmp/pkg"
  dpkg-deb --root-owner-group -Zxz -z6 -b "$tmp/pkg" "$2" >/dev/null
  rm -rf "$tmp"
}

made=()
for f in "${formats[@]}"; do
  case "$f" in
    deb) dest="recolo_${VERSION}_${DEB_ARCH}.deb"; repack_deb "$(pick "$BUNDLE_DIR/deb/*_${VERSION}_*.deb")" "$OUT/$dest"; made+=("$dest") ;;
    rpm) dest="recolo-${VERSION}-1.${RPM_ARCH}.rpm"; cp "$(pick "$BUNDLE_DIR/rpm/*-${VERSION}-*.rpm")" "$OUT/$dest"; made+=("$dest") ;;
    tarball) make_tarball; made+=("recolo-${VERSION}-linux-${ARCH}.tar.xz") ;;
    none) ;;
  esac
done

echo
if [ ${#made[@]} -eq 0 ]; then echo "✓ Built: $BIN (+ target/release/recolo, target/release/recolo-mcp)"; exit 0; fi
(cd "$OUT" && sha256sum recolo[-_]"${VERSION}"[-_]* > SHA256SUMS)
echo "✓ Packages in $ROOT/$OUT:"
for m in "${made[@]}"; do echo "    $m"; done
echo
echo "Install:  sudo apt install ./release/recolo_${VERSION}_${DEB_ARCH}.deb"
echo "      or  tar xJf recolo-${VERSION}-linux-${ARCH}.tar.xz && ./recolo-${VERSION}-linux-${ARCH}/install.sh"
