---
type: phase
phase: 8
status: in-progress
tags: [phase]
---
# Phase 8 — Polish & Distribution

> Make it shippable.

**Previous:** [[Phase 7 - Agent]] · **Next:** —

## Modules
- [[Updater & Distribution]]
- [[Onboarding & Docs]]
- [[Testing & CI]]

## Deliverables
- Themes + font settings, keymap editor
- Workspaces / restore open tabs on launch
- Code signing + notarization, DMG, auto-update
- Windows + Linux builds
- Crash reports (opt-in), docs site, onboarding

## Done when
- All deliverables checked in [[Progress Tracker#Phase 8 — Polish & Distribution]]
- Demo recorded and notes added below

## Notes
- Custom shortcuts live in `keymap.toml` (`[[binding]] keys / action / context`), loaded on top of the defaults; the Keyboard Shortcuts tab (⇧⌘/) lists every binding and reloads the file. See [[Actions & Keymap]].
- Query tabs (title, SQL, connection, database, saved query) are saved when the window loses focus and on quit, and reopened at launch. Table tabs are not restored yet.
- Crash reports are written locally to `crashes/` by the panic hook; the next launch shows a notice. Nothing is uploaded. See [[ADR-009 CI, releases and update notices]].
- Update check: one request to the GitHub Releases API at launch; a notice links to the release. Turn it off with `check_for_updates = false`.
- CI: tests on macOS, builds on Linux and Windows; `release.yml` builds a universal DMG, a Linux tarball and a Windows zip on `v*` tags. See [[Testing & CI]] and [[Updater & Distribution]].
- User guide: `docs/USER_GUIDE.md`. See [[Onboarding & Docs]].

Back to [[Roadmap]]
