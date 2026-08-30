#!/usr/bin/env bash
# Regenerate every screenshot in docs/screenshots/.
#
# Renders each scene headlessly through the real `Screen::render` code path
# (see crates/arcade-shots) and writes an SVG per scene. If `rsvg-convert`
# is on PATH, each SVG is also rasterised to a PNG — those are what the
# README embeds, so they look identical regardless of the reader's fonts.
#
#   ./scripts/screenshots.sh          # every scene
#   ./scripts/screenshots.sh tetris   # only scenes matching "tetris"
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

cargo run --quiet -p arcade-shots -- "$@"

if ! command -v rsvg-convert >/dev/null 2>&1; then
  echo
  echo "note: rsvg-convert not found — SVGs written, PNGs skipped." >&2
  echo "      install it with 'brew install librsvg' or 'apt install librsvg2-bin'." >&2
  exit 0
fi

shopt -s nullglob
for svg in docs/screenshots/*.svg; do
  png="${svg%.svg}.png"
  rsvg-convert "$svg" -o "$png"
  # Terminal captures use a handful of colours; a palette PNG is a fraction
  # of the size with no visible difference.
  if command -v magick >/dev/null 2>&1; then
    magick "$png" -strip PNG8:"$png"
  fi
done
echo "rasterised $(ls docs/screenshots/*.png | wc -l | tr -d ' ') png(s)"
