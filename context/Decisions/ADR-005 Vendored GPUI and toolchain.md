---
type: adr
status: accepted
tags: [adr]
---
# ADR-005: Vendored GPUI, local git deps, Rust 1.100

**Context:** The crates.io `gpui` (0.2.2) is a year old. A cargo git dependency on Zed clones its full history (GBs), and cargo also clones the full histories of Zed's git-sourced deps (wgpu etc.). The dev network is slow (~0.3–2 Mbit/s).

**Decision:**
- `scripts/fetch_vendor.sh` fetches **one commit** of Zed (`72bad71c`) with sparse checkout of only the 22 crates GPUI needs, plus 7 pinned git deps (font-kit, wgpu/naga, async-task, oo7, scap, wasm_thread, xim) into `vendor/` (~56 MB).
- The script rewrites those `git =` entries in the vendored manifests to local `path =` entries, so cargo never contacts GitHub.
- Zed at this commit needs **Rust 1.100** (it uses `trim_prefix`, `DropGuard`). We pin it in `rust-toolchain.toml` with the minimal profile.
- Dev builds use GPUI's `runtime_shaders` feature, because Xcode's Metal toolchain isn't installed. Release builds should install it (`xcodebuild -downloadComponent MetalToolchain`) and drop the feature.

**Consequences:** It builds reproducibly from ~56 MB of source. Upgrading GPUI means changing `ZED_REV` (and the git revs) in the script. Refines [[ADR-001 Pin GPUI to a git revision]].

Back to [[Decision Log]]
