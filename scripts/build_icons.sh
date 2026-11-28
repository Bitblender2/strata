#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BRAND="$ROOT/assets/brand"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

swiftc -O -o "$WORK/render" "$ROOT/scripts/render_svg.swift"

ICONSET="$WORK/Strata.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  "$WORK/render" "$BRAND/strata-icon.svg" "$ICONSET/icon_${size}x${size}.png" "$size" "$size" >/dev/null
  double=$((size * 2))
  "$WORK/render" "$BRAND/strata-icon.svg" "$ICONSET/icon_${size}x${size}@2x.png" "$double" "$double" >/dev/null
done
iconutil --convert icns --output "$BRAND/Strata.icns" "$ICONSET"

"$WORK/render" "$BRAND/strata-icon.svg" "$BRAND/strata-icon-1024.png" 1024 1024 >/dev/null
"$WORK/render" "$BRAND/strata-icon.svg" "$BRAND/strata-icon-256.png" 256 256 >/dev/null
"$WORK/render" "$BRAND/strata-mark.svg" "$BRAND/strata-mark-256.png" 284 256 >/dev/null

echo "icons written to $BRAND"
