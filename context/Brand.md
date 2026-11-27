---
type: reference
tags: [reference, brand]
---
# Brand

- **Logo**: four flowing layers (strata) in a dark rounded tile, coloured sky blue → blue → indigo → violet. Sky blue on top is a nod to [[AI Overview|Ciel]] (*ciel* = sky).
- **Sources**: `assets/brand/strata-icon.svg` (app icon, 1024 grid with macOS margins) and `assets/brand/strata-mark.svg` (layers only, transparent).
- **Generated** by `scripts/build_icons.sh` (Swift renderer `scripts/render_svg.swift` + `iconutil`): `Strata.icns`, `strata-icon-1024.png`, `strata-icon-256.png`, `strata-mark-256.png`.
- **In the app**: the icon on the welcome screen and the mark in the title bar are embedded PNGs (`crates/app/src/brand.rs`).
- **macOS bundle**: `scripts/bundle_macos.sh` builds `target/bundle/Strata.app` (bundle id `io.github.bitblender2.strata`, ad-hoc signed). Proper signing and notarization are part of [[Phase 8 - Polish & Distribution]].
- Palette: `#7dd3fc` `#38bdf8` · `#60a5fa` `#3b82f6` · `#818cf8` `#6366f1` · `#a78bfa` `#7c3aed` on `#1b2433` → `#0b1019`.

Back to [[Home]]
