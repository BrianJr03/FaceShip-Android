#!/bin/sh
# The app's icon: the launcher's picture of the ship, drawn from your game files (so it is made
# here and never committed), at each of Android's densities in app/icon-from-game, and the same
# ship at 512 pixels for Home's top screen (drawable-nodpi/ship_hero.png). Without them the app
# has Android's default icon and Home shows the planet. Needs the launcher built (`sb4 build`),
# python3 and, for the resizing, macOS's sips or ImageMagick. With the HD texture pack built, the
# ship comes from the pack's sharper copy.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(dirname "$HERE")
GAME=${1:-$ROOT/extracted}
OUT="$HERE/app/icon-from-game"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
"$ROOT/target/release/sb4-launcher" --write-icon "$GAME" "$WORK/ship.png" >/dev/null
for pair in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  density=${pair%%:*}
  size=${pair##*:}
  mkdir -p "$OUT/mipmap-$density"
  if command -v sips >/dev/null 2>&1; then
    sips -z "$size" "$size" "$WORK/ship.png" --out "$OUT/mipmap-$density/ic_launcher.png" >/dev/null
  else
    magick "$WORK/ship.png" -resize "${size}x${size}" "$OUT/mipmap-$density/ic_launcher.png"
  fi
done
# The PNG the launcher writes is 256 pixels across; its macOS icon file also holds the ship at
# 512 (the `ic09` entry), which is the HD pack's copy at its own size.
"$ROOT/target/release/sb4-launcher" --write-icon "$GAME" "$WORK/ship.icns" >/dev/null
mkdir -p "$OUT/drawable-nodpi"
python3 -I - "$WORK/ship.icns" "$OUT/drawable-nodpi/ship_hero.png" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
at = 8
while at < len(data):
    kind, length = data[at:at + 4], int.from_bytes(data[at + 4:at + 8], "big")
    if kind == b"ic09":
        open(sys.argv[2], "wb").write(data[at + 8:at + length])
        break
    at += length
else:
    sys.exit("no 512-pixel ship in the launcher's icon file")
PY
echo "the ship icon in app/icon-from-game"
