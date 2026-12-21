#!/usr/bin/env bash
# Regenerate the app icons from assets/app-icon/halopdf.svg and the Windows PDF file icon
# from assets/app-icon/halopdf-document.svg. Both are master vectors. halopdf-small.svg is the app icon
# without the letters, for sizes where they would be a smudge.
#
# Needs: resvg (brew install resvg / cargo install resvg) and python3 (stdlib only, for the .ico).
# On macOS, iconutil also writes the .icns. The outputs are committed, so building and packaging
# never need these tools. After running it, update the sha256 values in ATTRIBUTION.toml, then
# `cargo xtask assets --write`.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
SVG="$DIR/halopdf.svg"
SMALL="$DIR/halopdf-small.svg"
ID="io.github.winbeau.halopdf"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

command -v resvg >/dev/null || { echo "error: resvg not found (brew install resvg)" >&2; exit 1; }

# The master is a full-bleed 512 tile (rx=114): right for Windows and Linux. macOS icons follow
# Apple's grid instead: an 824 px body centred on a transparent 1024 canvas.
mac_grid() {
  echo '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 1024 1024">'
  echo '<image x="100" y="100" width="824" height="824" xlink:href="'"$1"'"/>'
  echo '</svg>'
}
mac_grid "$SVG" >"$TMP/macos.svg"
mac_grid "$SMALL" >"$TMP/macos-small.svg"

# The artwork for the app icon at a size: full bleed, and on Apple's grid, where the body is smaller.
art() { if (($1 <= 24)); then echo "$SMALL"; else echo "$SVG"; fi; }
mac_art() { if (($1 <= 32)); then echo "$TMP/macos-small.svg"; else echo "$TMP/macos.svg"; fi; }

render() {
  local src="$1" size="$2" out="$3"
  resvg -w "$size" -h "$size" "$src" "$out" </dev/null
}

# 1024 px PNG on Apple's grid (also the runtime Dock icon on macOS, see apps/halopdf/src/main.rs).
render "$(mac_art 1024)" 1024 "$DIR/halopdf-1024.png"

# Linux hicolor theme (full bleed; hicolor/256x256 is also the runtime icon on Windows and Linux).
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${s}x${s}/apps"
  render "$(art "$s")" "$s" "$DIR/hicolor/${s}x${s}/apps/$ID.png"
done
mkdir -p "$DIR/hicolor/scalable/apps"
cp "$SVG" "$DIR/hicolor/scalable/apps/$ID.svg"

# Windows .ico: PNG-compressed entries, 16-256 px. The document icon has its own resource
# in halopdf.exe; the app icon remains the first/default icon.
for name in halopdf halopdf-document; do
  ICO_PNGS=()
  for s in 16 20 24 32 40 48 64 128 256; do
    src="$DIR/$name.svg"
    [[ "$name" == halopdf ]] && src="$(art "$s")"
    render "$src" "$s" "$TMP/$name-$s.png"
    ICO_PNGS+=("$TMP/$name-$s.png")
  done
  python3 - "$DIR/$name.ico" "${ICO_PNGS[@]}" <<'PY'
import struct, sys
out, pngs = sys.argv[1], sys.argv[2:]
blobs = [open(p, "rb").read() for p in pngs]
head = struct.pack("<HHH", 0, 1, len(blobs))
entries, data, offset = b"", b"", 6 + 16 * len(blobs)
for b in blobs:
    w, h = struct.unpack(">II", b[16:24])  # IHDR
    entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(b), offset)
    data += b
    offset += len(b)
open(out, "wb").write(head + entries + data)
PY
done

# macOS .icns.
if command -v iconutil >/dev/null; then
  SET="$TMP/halopdf.iconset"
  mkdir -p "$SET"
  for s in 16 32 128 256 512; do
    render "$(mac_art "$s")" "$s" "$SET/icon_${s}x${s}.png"
    render "$(mac_art $((s * 2)))" $((s * 2)) "$SET/icon_${s}x${s}@2x.png"
  done
  iconutil -c icns -o "$DIR/halopdf.icns" "$SET"
else
  echo "warning: iconutil not found (macOS only); halopdf.icns not regenerated" >&2
fi
echo "icons written to $DIR"
