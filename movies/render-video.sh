#!/bin/bash
# Renders a film to a video file: every frame offscreen (tcdemo --script),
# the score as a WAV (tcdemo --wav), muxed by ffmpeg.
#
#   movies/render-video.sh movies/terminal.film out.mp4 [WxH] [FPS] [SCALE]
#
# WxH defaults to 1920x1080, FPS to 60 (60 must divide by it), SCALE (the
# raymarch's fraction of the picture, FILM_SCALE) to 1. Frames go to a
# folder beside the output, removed when the video is made.
set -euo pipefail
film=${1:?film file}
out=${2:?output .mp4}
size=${3:-1920x1080}
fps=${4:-60}
scale=${5:-1}
step=$((60 / fps))
here=$(cd "$(dirname "$0")/.." && pwd)
bin=${FILM_BIN:-$here/target/release/tcdemo}
frames="$out.frames"
mkdir -p "$frames"
"$bin" "$film" --wav "$out.wav"
# the film's length in frames, from its bars and tempo
bpm=$(awk '$1 == "bpm" { print $2 }' "$film")
bars=$(awk -F'|' 'NF >= 3 && $1 !~ /^#/ { gsub(/ /, "", $2); s += $2 } END { print s }' "$film")
count=$(awk -v b="$bars" -v t="$bpm" -v f="$fps" 'BEGIN { printf "%d", b * 240 / t * f }')
echo "$film: $bars bars at $bpm bpm, $count frames at $fps fps, ${size}, scale $scale"
{
    echo "wait playing 1000000"
    for ((i = 0; i < count; i++)); do
        if ((step > 1)); then echo "frames $((step - 1))"; fi
        printf 'shot %s/%06d.png\n' "$frames" "$i"
    done
    echo quit
} | FILM_SCALE=$scale "$bin" "$film" --script "$size" | awk '/^err/ { print; fflush() } /^ok shot/ { n++; if (n % 600 == 0) { print n " frames"; fflush() } }'
ffmpeg -v error -y -framerate "$fps" -i "$frames/%06d.png" -i "$out.wav" \
    -c:v libx264 -preset slow -crf 16 -pix_fmt yuv420p -c:a aac -b:a 256k -shortest "$out"
rm -rf "$frames" "$out.wav"
echo "$out"
