#!/usr/bin/env bash
# usage: compare.sh a.png b.png [fuzz_percent=1] -> prints "diff_pixels total_pixels percent", writes <b>.diff.png
set -euo pipefail
a=$1; b=$2; fuzz=${3:-1}
diff_img="${b%.png}.diff.png"
ae=$(compare -metric AE -fuzz "${fuzz}%" "$a" "$b" "$diff_img" 2>&1 || true)
ae=${ae%% *}
total=$(identify -format '%[fx:w*h]' "$a")
awk -v ae="$ae" -v t="$total" 'BEGIN{printf "%d %d %.4f%%\n", ae, t, ae*100/t}'
