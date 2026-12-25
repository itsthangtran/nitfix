#!/bin/sh
# Renders the committed icon files from the SVG sources. Needs `brew install librsvg`.
set -eu
cd "$(dirname "$0")"
set_dir=$(mktemp -d)/AppIcon.iconset
mkdir "$set_dir"
trap 'rm -rf "$(dirname "$set_dir")"' EXIT
for size in 16 32 128 256 512; do
  rsvg-convert -w $size -h $size app-icon.svg -o "$set_dir/icon_${size}x${size}.png"
  rsvg-convert -w $((size * 2)) -h $((size * 2)) app-icon.svg -o "$set_dir/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$set_dir" -o AppIcon.icns
rsvg-convert -w 18 -h 18 menu-bar.svg -o MenuBarTemplate.png
rsvg-convert -w 36 -h 36 menu-bar.svg -o MenuBarTemplate@2x.png
