# Owl release plan

Written 2027-01-01 from the 167 Owl issues in Hoopoe: 21 done, 17 epics and 129 open work items.

## Decisions

- Version 1.0 is screenshots only. Recording and Studio follow it.
- Owl Cloud, Cloud Pro and the Mac version are parked.
- Owl is free for now, so no licensing or checkout.
- Releases stay unsigned, so Windows will warn on install.

## Every phase is released when

- its issues meet their acceptance lines, or what is left is written on the issue;
- CI and the built-app check pass and cover the new features;
- the README and release notes match the build;
- the installer is published and the issues are updated in Hoopoe.

## Phases

| Phase | Release | Issues |
|---|---|---|
| 1 | v0.2.0 · Release what is already built | 8 |
| 2 | v0.3.0 · Finished editor | 8 |
| 3 | v0.4.0 · Finished capture | 9 |
| 4 | v0.5.0 · Quick Access and pinned windows | 10 |
| 5 | v0.6.0 · History and preferences | 8 |
| 6 | v0.7.0 · Scrolling capture, first run and polish | 8 |
| 7 | v1.0.0 · Release | 9 |
| 8 | v1.1 · Screen recording and GIF | 12 |
| 9 | v1.2 · Studio editor | 8 |
| 10 | v1.3 · Studio zooms and styling | 8 |

## Phase 1 — v0.2.0 · Release what is already built (8 issues)

Everything merged since v0.1.1 (editor, redaction, Capture Text, All-In-One, settings) in an installer that updates itself.

**Release when:** An installed v0.2.0 updates to a later test build on its own; redaction tests and CI gates are required before a release.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-376 | OCR-01 · On-device OCR engine with bounding boxes, languages and offline guarantee | In Progress |
| SMO-377 | OCR-02 · Capture Text interface, region picker and clipboard results | In Progress |
| SMO-390 | ANN-10 · Blur/pixelate/solid privacy redaction with hardened export compiler | In Progress |
| SMO-422 | PRF-03 · Shortcut preferences with recorder, conflicts and reset | In Progress |
| SMO-448 | QAR-01 · Test strategy, fixture corpus and CI quality gates | Todo |
| SMO-449 | QAR-02 · Security hardening: IPC allowlist, CSP, input validation, secrets and dependency audit | Todo |
| SMO-456 | QAR-09 · Windows packaging, code signing, installer and clean uninstall | Todo |
| SMO-457 | QAR-10 · Signed auto-update channels, staged rollout and rollback | Todo |

## Phase 2 — v0.3.0 · Finished editor (8 issues)

All drawing, crop and redaction tools finished against Figma, and projects you can save and reopen.

**Release when:** A project survives a crash and reopens; no hidden pixel can be recovered from any export. Also wires up autosave (SMO-373).

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-381 | ANN-01 · ImageProject scene graph, render plan and undo/redo command history | In Progress |
| SMO-382 | ANN-02 · Annotate editor shell, canvas gestures, selection and layer controls | In Progress |
| SMO-383 | ANN-03 · Arrow, rectangle, ellipse and line vector tools | In Progress |
| SMO-384 | ANN-04 · Pencil, Smart Highlighter, editable text, numbered counter and spotlight | In Progress |
| SMO-385 | ANN-05 · Color picker, saved palette, styles and object styling controls | In Progress |
| SMO-386 | ANN-06 · Crop, resize, rotate and flip with editable transforms | In Progress |
| SMO-391 | ANN-11 · Editable .owl image projects, reopen, revert and delivery actions | Todo |
| SMO-450 | QAR-03 · Adversarial redaction security suite with zero-recoverable-pixel release gate | Todo |

## Phase 3 — v0.4.0 · Finished capture (9 issues)

Window capture, self-timer, window styling, output formats, and correct selection at different screen scalings.

**Release when:** Every bar mode except Scrolling and Record works. Also adds the missing countdown for the self-timer (SMO-358).

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-349 | PLT-05 · Window/display manager for overlays, multi-monitor DPI and z-order | In Progress |
| SMO-354 | CAP-02 · Area selection overlay with freeze, crosshair, magnifier and ratio lock | In Progress |
| SMO-355 | CAP-03 · Window picker with highlight, title/app badge and occluded capture | Todo |
| SMO-356 | CAP-04 · Fullscreen capture, cursor inclusion and desktop-clutter hiding | In Progress |
| SMO-357 | CAP-05 · Capture Previous Area with stale-display recovery | In Progress |
| SMO-361 | CAP-09 · Window screenshot styling: rounded border, shadow, padding and alpha | Backlog |
| SMO-362 | CAP-10 · Output formats, color profiles and thumbnail encoding pipeline | In Progress |
| SMO-363 | CAP-11 · Capture state machine, immutable asset publication and latency instrumentation | In Progress |
| SMO-451 | QAR-04 · Capture conformance matrix: mixed DPI, multi-display, hotplug and color | Todo |

## Phase 4 — v0.5.0 · Quick Access and pinned windows (10 issues)

The thumbnail that appears after a capture, drag into other apps, pin on top, and choosing what happens after capture.

**Release when:** A capture can be copied, saved, dragged, annotated or pinned without opening Owl. Also wires up SMO-364 and SMO-370.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-340 | DSN-02 · Build React app shell, window surfaces and state routing | In Progress |
| SMO-365 | QAH-02 · Quick Access overlay UI: preview, metadata and action states | Todo |
| SMO-366 | QAH-03 · Copy and Save actions with native clipboard and export formats | In Progress |
| SMO-367 | QAH-04 · Drag and drop native files from Quick Access to other apps | Todo |
| SMO-368 | QAH-05 · Annotate, Cloud, Pin, preview and context actions from overlay | Todo |
| SMO-369 | QAH-06 · Overlay positioning, stacking, auto-close, temporary hide and restore | In Progress |
| SMO-379 | PIN-01 · Pinned window creation, move, resize, opacity and restore | In Progress |
| SMO-380 | PIN-02 · Lock mode click-through, pin appearance and recovery affordances | In Progress |
| SMO-420 | PRF-01 · Preferences window shell, navigation, search and section routing | Todo |
| SMO-421 | PRF-02 · General preferences and interactive After-Capture matrix | Todo |

## Phase 5 — v0.6.0 · History and preferences (8 issues)

A History that restores captures, the remaining preference pages, file naming, QR codes and an About page.

**Release when:** Every setting in the design can be changed and survives a restart. Also wires up purge jobs (SMO-375) and diagnostics (SMO-351).

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-371 | DAT-01 · SQLite schema, migrations and typed repositories | Todo |
| SMO-374 | HIS-01 · Capture History gallery with search, filters and restore | In Progress |
| SMO-378 | OCR-03 · QR/barcode decoding, link cleanup and OCR text preferences | Backlog |
| SMO-423 | PRF-04 · Screenshot and recording capture preferences | Todo |
| SMO-424 | PRF-05 · Annotate and Advanced preferences including OCR, history and local automation permissions | Todo |
| SMO-425 | PRF-06 · Quick Access, Cloud and Wallpaper preference panels | Todo |
| SMO-426 | PRF-07 · File-name format builder, tokens, live preview and sanitization | Todo |
| SMO-428 | PRF-09 · About, license/update UI, settings import/export/reset and diagnostics | Backlog |

## Phase 6 — v0.7.0 · Scrolling capture, first run and polish (8 issues)

Vertical and horizontal scrolling capture, first-run guidance, motion and visual consistency.

**Release when:** Scrolling capture works in a browser and a long document; visual checks run in CI.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-338 | FND-05 · Close research gaps for onboarding, errors, shortcuts and target envelope | Todo |
| SMO-341 | DSN-03 · Port bespoke Owl visuals into reusable React components | Todo |
| SMO-342 | DSN-04 · Integrate Cilo public registry and select shadcn Base UI blocks | Todo |
| SMO-343 | DSN-05 · Component gallery, visual regression and accessibility checks | Todo |
| SMO-344 | DSN-06 · Motion language, iconography and original artwork rules | Backlog |
| SMO-359 | CAP-07 · Vertical scrolling capture engine with overlap stitching and progress | Todo |
| SMO-360 | CAP-08 · Horizontal scrolling, sticky-content handling and stitch quality review | Todo |
| SMO-427 | PRF-08 · First-run onboarding, permission center and guided first capture | Backlog |

## Phase 7 — v1.0.0 · Release (9 issues)

No new features: crash drills, speed, accessibility, beta feedback, user docs and privacy page.

**Release when:** The release checklist is signed off.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-335 | FND-02 · Build 131-feature requirements traceability matrix and release waves | Todo |
| SMO-452 | QAR-05 · Crash-recovery and fault-injection drills across capture, edit, record and export | Todo |
| SMO-453 | QAR-06 · Performance budgets, benchmarks and profiling for critical paths | Todo |
| SMO-454 | QAR-07 · Accessibility, keyboard-only, reduced motion and localization audit | Todo |
| SMO-455 | QAR-08 · Local quality metrics and opt-in privacy-safe crash reporting | Todo |
| SMO-458 | QAR-11 · Release candidate checklist, support runbook and go/no-go sign-off | Todo |
| SMO-459 | QAR-12 · Closed beta field test, triage loop and release exit metrics | Backlog |
| SMO-471 | GTM-05 · Documentation portal and task-based user guides | Backlog |
| SMO-473 | GTM-07 · Privacy policy, terms, trust/security page and compliance checks | Backlog |

## Phase 8 — v1.1 · Screen recording and GIF (12 issues)

Record area, window or screen with audio and camera; export MP4 and GIF.

**Release when:** A recording survives a crash and plays with sound in sync.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-392 | REC-01 · Recording preflight, permissions and device/capability discovery | In Review |
| SMO-393 | REC-02 · Recording state machine, countdown and floating controls HUD | In Review |
| SMO-394 | REC-03 · Screen video capture for area, window and fullscreen with quality controls | Todo |
| SMO-395 | REC-04 · GIF recording pipeline with palette optimization and preview | Todo |
| SMO-396 | REC-05 · Microphone recording, system-audio loopback and A/V sync foundation | In Progress |
| SMO-397 | REC-06 · Camera bubble capture and preview with separate raw track | Todo |
| SMO-398 | REC-07 · Signal recorder: cursor samples, clicks, keystrokes and timing map | In Progress |
| SMO-399 | REC-08 · Standard vs Studio recording projects, finalization and reopen | In Progress |
| SMO-400 | REC-09 · Recording crash recovery, disk pressure and device-loss partial finalize | Todo |
| SMO-415 | EXP-03 · Hardware-accelerated H.264 encode with CPU fallback and muxing | Todo |
| SMO-417 | EXP-05 · Derivative cache, video/GIF thumbnails and preview proxy generation | In Progress |
| SMO-418 | EXP-06 · A/V sync, dropped-frame and export performance validation harness | In Progress |

## Phase 9 — v1.2 · Studio editor (8 issues)

Timeline, trim and cut, preview, audio levels and export.

**Release when:** An edited video exports exactly as previewed.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-401 | STU-01 · VideoProject model, source signal tracks, revisions and persistence | Todo |
| SMO-402 | STU-02 · Studio three-pane editor shell and contextual inspector framework | Todo |
| SMO-403 | STU-03 · Studio preview renderer, playback transport and scrub/frame-step | Todo |
| SMO-404 | STU-04 · Timeline trim, split at playhead, cut ranges and undo/redo | Todo |
| SMO-409 | STU-09 · Audio inspector: mic/system levels, mute, channel mix and waveforms | Todo |
| SMO-413 | EXP-01 · Shared deterministic video frame/audio evaluator for preview and export | Todo |
| SMO-414 | EXP-02 · Export video dialog, resolutions, quality and estimated size | In Progress |
| SMO-416 | EXP-04 · Background export job queue, progress, cancel, retry and notifications | In Progress |

## Phase 10 — v1.3 · Studio zooms and styling (8 issues)

Automatic zoom, cursor, keystrokes, camera and background controls.

**Release when:** Each inspector changes both preview and export.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-405 | STU-05 · Smart automatic zoom detection and suggestion algorithm | Todo |
| SMO-406 | STU-06 · Zoom inspector and timeline authoring for manual/follow-cursor regions | Todo |
| SMO-407 | STU-07 · Cursor inspector: size/style, smoothing, clicks, ripples, idle and typing behavior | Todo |
| SMO-408 | STU-08 · Keystrokes inspector: themes, position, command-only scope and disabled state | Todo |
| SMO-410 | STU-10 · Camera inspector: shape, placement, mirror, size and shrink-on-zoom | Todo |
| SMO-411 | STU-11 · Video background inspector and aspect-ratio presets | Todo |
| SMO-412 | STU-12 · Motion blur, zoom animation character and honest Standard-mode editor | Todo |
| SMO-419 | EXP-07 · Export current video frame as image and post-export Quick Access handoff | Backlog |

## Parked (32 issues)

### Owl Cloud (12)

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-429 | CLD-01 · Cloud service architecture, domain schema, storage buckets and dev environment | Todo |
| SMO-430 | CLD-02 · Accounts, workspaces, desktop device auth and session security | Todo |
| SMO-431 | CLD-03 · Resumable idempotent upload API with signed multipart storage | Todo |
| SMO-432 | CLD-04 · Desktop upload queue, offline retry, progress and link handoff | Todo |
| SMO-433 | CLD-05 · Share-link tokens, signed asset access, revocation and expiry policy foundation | Todo |
| SMO-434 | CLD-06 · Public Owl share viewer for images and video with access-state pages | Todo |
| SMO-435 | CLD-07 · Owl Cloud library dashboard with search, tags, filters and media management | Todo |
| SMO-436 | CLD-08 · Automatic video transcript generation, timestamp indexing and search API | Todo |
| SMO-437 | CLD-09 · Shared video review: transcript sync, timestamped comments and replies | Todo |
| SMO-438 | CLD-10 · Privacy-respecting engagement counts, view notifications and activity feed | Todo |
| SMO-439 | CLD-11 · Cloud media lifecycle, retention purge, data export and background workers | Todo |
| SMO-440 | CLD-12 · Rich link unfurls and Slack/Teams preview integration | Backlog |

### Owl Cloud Pro (7)

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-441 | PRO-01 · Teams, invitations, roles, member offboarding and ownership transfer | Backlog |
| SMO-442 | PRO-02 · SSO (OIDC/SAML), SCIM provisioning and domain claim | Backlog |
| SMO-443 | PRO-03 · Access policy engine: passwords, expiry, view limits, download and indexing controls | Backlog |
| SMO-444 | PRO-04 · Custom share domain with DNS verification, TLS certificate and routing | Backlog |
| SMO-445 | PRO-05 · Brand kit, recipient preview and white-label sharing settings | Backlog |
| SMO-446 | PRO-06 · Workspace admin console, audit log, retention controls and data governance | Backlog |
| SMO-447 | PRO-07 · Mentions, reactions, resolution, notification preferences and reviewer identity | Backlog |

### macOS (7)

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-460 | MAC-01 · Platform abstraction audit and macOS build/CI target | Backlog |
| SMO-461 | MAC-02 · ScreenCaptureKit capture adapter for area, window and fullscreen | Backlog |
| SMO-462 | MAC-03 · macOS input telemetry, accessibility permissions and shortcut conventions | Backlog |
| SMO-463 | MAC-04 · CoreAudio microphone/system audio and VideoToolbox encode adapters | Backlog |
| SMO-464 | MAC-05 · macOS permissions, Keychain, signing/notarization, DMG and updates | Backlog |
| SMO-465 | MAC-06 · macOS UX parity: menu-bar app, shortcuts, drag/clipboard and platform styling | Backlog |
| SMO-466 | MAC-07 · macOS parity matrix, physical device smoke test and beta readiness | Backlog |

### Selling and marketing Owl (6)

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-467 | GTM-01 · Owl marketing website and original product story | Backlog |
| SMO-468 | GTM-02 · Pricing, entitlements, license issuance and subscription state | Backlog |
| SMO-469 | GTM-03 · Desktop license activation, device management and offline entitlement checks | Backlog |
| SMO-470 | GTM-04 · Checkout, billing, invoices, plan quotas and subscription portal | Backlog |
| SMO-472 | GTM-06 · Support intake, feedback triage, customer email and incident communications | Backlog |
| SMO-474 | GTM-08 · Privacy-respecting funnel analytics and activation/growth metrics | Backlog |

## Side track: AI code review (9 issues)

Internal tooling. No release waits for it.

| Issue | Title | Status on 2027-01-01 |
|---|---|---|
| SMO-476 | CRV-01 · Evaluate and pin Open Code Review CLI, versions and review modes | Todo |
| SMO-477 | CRV-02 · Privacy, data-flow and secret-handling policy for AI code review | Todo |
| SMO-478 | CRV-03 · Local developer workflow, scripts and agent delegation setup | Todo |
| SMO-479 | CRV-04 · Author Owl-specific OCR rules for Rust/Tauri, React, redaction and cloud | Todo |
| SMO-480 | CRV-05 · GitHub Actions CI review workflow with inline PR comments | Todo |
| SMO-481 | CRV-06 · Findings severity model, triage workflow and advisory-to-blocking gate policy | Todo |
| SMO-482 | CRV-07 · Benchmark review quality on Owl Rust/Tauri and TypeScript defect corpus | Todo |
| SMO-483 | CRV-08 · Operate review service: metrics, feedback loop, cost control and upgrades | Todo |
| SMO-484 | CRV-09 · Contributor documentation, DSH/agent skill and optional read-only context MCP | Todo |

## Marked Done but not usable in the app

| Issue | What exists | What is missing | Phase |
|---|---|---|---|
| SMO-358 | Timer engine | Countdown and capture wiring | 3 |
| SMO-373 | Crash-safe journal | Editor autosave and recovery prompt | 2 |
| SMO-364, SMO-370 | Quick Access and after-capture engines | The overlay window and real actions | 4 |
| SMO-375 | Retention rules | Scheduled purge | 5 |
| SMO-351 | Diagnostics core | Any way to reach it | 5 |

## Limits

- The issues have no estimates, so this plan has no dates. The project's target in Hoopoe is 2027-06-30 and has not been checked against it.
- Mixed screen scaling and multi-monitor (SMO-451) need hardware that CI does not have.
- The closed beta (SMO-459) needs people other than us to use Owl.
- SMO-456 asks for code signing; it closes without it.
