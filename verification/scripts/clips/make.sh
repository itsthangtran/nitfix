#!/bin/bash
# Films the clips of the README in the VM and turns them into the pictures in docs/images.
#   verification/scripts/clips/make.sh [film|gif] [clip...]   both steps and every clip without arguments
# The first film run after a start of the VM needs minutes, because macOS loads its text recognition.
# Needs ffmpeg and `brew install librsvg`. Start lane b with a display of 1280x800 first.
set -euo pipefail
cd "$(dirname "$0")/../../.."
steps="film gif"
case "${1:-}" in film | gif) steps=$1; shift ;; esac
[ $# -gt 0 ] || set -- cut-paste copy-text green-button cat-mode
runs=verification/runs
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# caption <text> <file>: the keys being pressed, as a label on the clip.
caption() {
  local width=$((${#1} * 17 + 56))
  cat >"$work/caption.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" width="$width" height="60"><rect width="$width" height="60" rx="16" fill="#12343a"/>
<text x="50%" y="40" text-anchor="middle" fill="#fff" font-family="Helvetica Neue" font-size="28" font-weight="600">$1</text></svg>
SVG
  rsvg-convert "$work/caption.svg" -o "$2"
}

gif() { # gif <name> <crop> <width>
  local name=$1 crop=$2 width=$3 filter inputs=() count last=base n=0
  local film=$runs/$name.mov log=$runs/$name.json
  # `lead` is how long the camera ran before the first move.
  local from to
  from=$(jq -r '.lead' "$log")
  to=$(jq -r '.lead + .acted' "$log")
  count=$(jq '.events | length' "$log")
  # A film ends with its last change, so hold that picture.
  filter="[0:v]tpad=stop_mode=clone:stop_duration=9,fps=30,crop=$crop[base]"
  while [ $n -lt "$count" ]; do
    caption "$(jq -r ".events[$n].text" "$log")" "$work/$n.png"
    inputs+=(-i "$work/$n.png")
    local at end
    at=$(jq -r ".lead + .events[$n].at" "$log")
    end=$(jq -r ".lead + .events[$n].at + .events[$n].for" "$log")
    filter+=";[$last][$((n + 1)):v]overlay=(W-w)/2:H-h-22:enable='between(t,$at,$end)'[c$n]"
    last=c$n
    n=$((n + 1))
  done
  filter+=";[$last]trim=$from:$to,setpts=PTS-STARTPTS,fps=15,scale=$width:-2:flags=lanczos,split[a][b];[a]palettegen=max_colors=200[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle"
  ffmpeg -v error -y -i "$film" ${inputs[@]+"${inputs[@]}"} -filter_complex "$filter" -loop 0 "docs/images/$name.gif"
  ls -l "docs/images/$name.gif" | awk '{print $5, $9}'
}

if [[ $steps == *film* ]]; then
  LEASE_SECONDS=600 tools/vm.sh lease b verification/scripts/lib/guest.sh clips/film.py "$@"
fi
if [[ $steps == *gif* ]]; then
  for name in "$@"; do
    case $name in
      cut-paste) gif "$name" 1100:470:90:120 1100 ;;
      copy-text) gif "$name" 1136:710:74:28 800 ;;
      green-button) gif "$name" 1280:800:0:0 800 ;;
      cat-mode) gif "$name" 1024:640:200:0 800 ;;
    esac
  done
fi
