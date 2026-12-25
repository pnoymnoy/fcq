#!/bin/sh
# FCQ's own icon theme, app/icons/fcq: KDE's Breeze icons (LGPL-3.0-or-later) for the icon names
# FCQ's QML uses, at 16 and 22 px. Used wherever KDE's style isn't drawing (qapp.cpp) and tinted
# with the text color, so each must be one color: the few Breeze ones that aren't come from a
# one-color drawing of the same idea (`stand_in`). Run after adding an icon name. Takes the
# installed Breeze or the folder given. Fails on a name Breeze lacks or one not one-colored.
set -eu
cd "$(dirname "$0")/../app"
breeze=${1:-/usr/share/icons/breeze}
out=icons/fcq
rm -rf "$out/16" "$out/22"
mkdir -p "$out/16" "$out/22"
# The names: icon-like strings on the QML's icon lines, less FCQ's own icons (icons/*.svg). A few
# non-icons Breeze happens to have come along. They're small. Breeze's warning (orange, white "!")
# would tint to a blob.
stand_in() {
    case $1 in dialog-warning) echo flag ;; *) echo "$1" ;; esac
}
missing=
for n in $(grep -h icon qml/*.qml | grep -oE '"[a-z0-9]+(-[a-z0-9]+)*"' | tr -d '"' | sort -u); do
    [ -e "icons/$n.svg" ] && continue
    found=
    for s in 16 22; do
        f=$(ls "$breeze"/*/"$s/$(stand_in "$n").svg" 2>/dev/null | head -1)
        [ -n "$f" ] && cp -L "$f" "$out/$s/$n.svg" && found=1
    done
    [ -z "$found" ] && case $n in *-*) missing="$missing $n" ;; esac
done
cat > "$out/index.theme" <<EOF
[Icon Theme]
Name=FCQ
Comment=Breeze's icons for the names FCQ uses (packaging/breeze-icons.sh)
Directories=16,22

[16]
Size=16
Type=Fixed

[22]
Size=22
Type=Fixed
EOF
echo "$(ls "$out/16" | wc -l) icons at 16 px, $(ls "$out/22" | wc -l) at 22 px"
[ -z "$missing" ] || { echo "not in Breeze:$missing" >&2; exit 1; }
# One color: Breeze's dark gray and nothing else (its red marks removal, tinted, that's fine).
colored=$(grep -liE '#(f67400|fff|ffffff|000000|209ae7|6c7a89|3daee9|27ae60|fdbc4b)\b' "$out"/*/*.svg || true)
[ -z "$colored" ] || { echo "not one color (give it a stand_in):" $colored >&2; exit 1; }
