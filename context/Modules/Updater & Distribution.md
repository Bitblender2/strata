---
type: module
status: in-progress
phase: 8
layer: Core
crate: app
tags: [module, phase-8, layer/core]
---
# Updater & Distribution

> Signing, notarization, DMG, auto-update, cross-platform builds.

**Phase:** [[Phase 8 - Polish & Distribution]] · **Layer:** [[Architecture#Core|Core]] · **Crate:** `app`

## Scope
- `.github/workflows/release.yml`: on a `v*` tag, checks the tag against the Cargo version, builds `aarch64` + `x86_64` and merges them with `lipo`, bundles `Strata.app` (`scripts/bundle_macos.sh --binary`), signs and notarizes when the Apple secrets exist, and makes a DMG; also a Linux tarball (binary, icon, `.desktop` file) and a Windows zip. Published with generated release notes.
- `crates/app/src/updates.rs`: one GitHub Releases API request at launch, version comparison (tested), a notice with a Download link; dismissing remembers that version.
- Decision: [[ADR-009 CI, releases and update notices]]

## Depends on
- _(none)_

## Used by
- _(none yet)_

## Notes / open questions
- 

Back to [[Modules Index]] · [[Progress Tracker]]
