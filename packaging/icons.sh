#!/bin/sh
# app/icons/fcq.svg (the word) is used from 32 px up and as the logo. app/icons/fcq-small.svg (the Q
# alone) for 16-24 px (tray), where the word doesn't read. Renders the PNGs the program uses (see
# build.rs), the AppImage's, and Windows' fcq.ico. Needs rsvg-convert (Qt's SVG renderer lacks the
# filters and masks they use) and ImageMagick. Rerun after changing an SVG.
set -eu
cd "$(dirname "$0")/../app/icons"
for s in 16 22; do rsvg-convert -w $s -h $s fcq-small.svg -o fcq-$s.png; done
# The Q at double size: tray at any scale and the icon theme's 16x16@2 and 22x22@2 (a 22 px panel
# slot on a 1.5x screen takes 22x22@2, not the word at 32).
for s in 32 44; do rsvg-convert -w $s -h $s fcq-small.svg -o fcq-small-$s.png; done
for s in 32 48 64 256; do rsvg-convert -w $s -h $s fcq.svg -o fcq-$s.png; done
rsvg-convert -w 256 -h 256 fcq.svg | magick - -trim +repage logo-256.png
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
for s in 20 24; do rsvg-convert -w $s -h $s fcq-small.svg -o "$tmp/$s.png"; done
rsvg-convert -w 40 -h 40 fcq.svg -o "$tmp/40.png"
magick fcq-16.png "$tmp/20.png" "$tmp/24.png" fcq-32.png "$tmp/40.png" fcq-48.png fcq-64.png fcq-256.png fcq.ico
