#!/bin/sh
# Renders the committed icon files from the SVG sources. Needs `brew install librsvg`.
set -eu
cd "$(dirname "$0")"
set_dir=$(mktemp -d)/AppIcon.iconset
mkdir "$set_dir"
trap 'rm -rf "$(dirname "$set_dir")"' EXIT
icon() {
  if [ "$1" -le 32 ]; then source=app-icon-small.svg; else source=app-icon.svg; fi
  rsvg-convert -w "$1" -h "$1" "$source" -o "$set_dir/$2.png"
}
for size in 16 32 128 256 512; do
  icon $size "icon_${size}x${size}"
  icon $((size * 2)) "icon_${size}x${size}@2x"
done
iconutil -c icns "$set_dir" -o AppIcon.icns
rsvg-convert -w 18 -h 18 menu-bar.svg -o MenuBarTemplate.png
rsvg-convert -w 36 -h 36 menu-bar.svg -o MenuBarTemplate@2x.png
