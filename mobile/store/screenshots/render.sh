#!/bin/sh
# Renders App Store screenshots for every required slot from template.html.
set -e
cd "$(dirname "$0")"
C="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
OUT=en; TMP=$(mktemp -d)
mkdir -p "$OUT/iphone-6.3" "$OUT/iphone-6.1" "$OUT/iphone-6.9" "$OUT/iphone-6.5" "$OUT/ipad-13" "$OUT/ipad-12.9"
shot() { "$C" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=3 \
  --window-size="$1" --virtual-time-budget=4000 --screenshot="$2" "file://$PWD/template.html?$3" 2>/dev/null; }
for i in 1 2 3 4 5 6; do
  shot 440,956 "$TMP/p$i.png" "s=$i"
  shot 688,918 "$TMP/t$i.png" "d=ipad&s=$i"
  # iPhone 6.9" 1320x2868, 6.5" 1284x2778
  magick "$TMP/p$i.png" -alpha off "PNG24:$OUT/iphone-6.9/0$i.png"
  magick "$TMP/p$i.png" -alpha off -resize 1284x -gravity north -crop 1284x2778+0+0 +repage "PNG24:$OUT/iphone-6.5/0$i.png"
  # iPhone 6.3" 1206x2622, 6.1" 1179x2556
  magick "$TMP/p$i.png" -alpha off -resize '1206x2622!' "PNG24:$OUT/iphone-6.3/0$i.png"
  magick "$TMP/p$i.png" -alpha off -resize 1179x -gravity north -crop 1179x2556+0+0 +repage "PNG24:$OUT/iphone-6.1/0$i.png"
  # iPad 13" 2064x2752, 12.9" 2048x2732
  magick "$TMP/t$i.png" -alpha off -gravity north -crop 2064x2752+0+0 +repage "PNG24:$OUT/ipad-13/0$i.png"
  magick "$TMP/t$i.png" -alpha off -gravity north -crop 2064x2752+0+0 +repage -resize '2048x2732!' "PNG24:$OUT/ipad-12.9/0$i.png"
done
rm -rf "$TMP"
