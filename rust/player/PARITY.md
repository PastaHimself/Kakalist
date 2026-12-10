# Can this replace the original app?

**No.** This branch is an opt-in Rust migration in the existing app, plus a
separate Linux offline player. An engine passing its own tests does not make
the Android, iOS or desktop product a complete rewrite. This checklist
distinguishes working user paths from missing ones. See the draft PR for exact
hosted revisions; a green earlier commit is not a green final head.

| User journey | Demonstrated | Still required before replacement |
|---|---|---|
| Import a playlist | Real JVM picker with encoded M3U fixtures, Rust JNI, and connected Android document import. Apple SDKs linked real C consumers. | Verify iOS application on ARM simulator plus picker/runtime behavior; packaged defaults and other exports. |
| Find music and queue a result | Original desktop filtered-search UI path uses existing parsers/blocklist, with an optional Rust page planner and anonymous search; offline fixtures prove identity/selection. | Home, artist/album pages, discovery and recommendations; independently verify non-fixture categories and app-wide pagination. Never treat a search hit as a playable stream. |
| Play local tracks | Linux X11 window and mpv on generated audio: play/pause, seek, next/previous, repeated occurrences, EOF/error, stop/close cleanup. Media bytes also reached the existing desktop decoder via a bounded transport fixture. | Full desktop media-session integration, Android background/focus/lock-screen with real device controls, iOS AVAudioSession interruption and playback; release packaging. |
| Edit a queue | Original desktop player and Android Exo player opt into matching Rust edit planning. Hosted Android 35 passed real queue operations, selected duplicate identity and undo against the unchanged reference. | Other queue mutations/next-track startup, persistence, shuffle and resumption across platform service lifecycles, not simply planning results. |
| Import and browse saved music | Real original desktop backup writer to Rust without uploading/expanding settings; read-only sanitized native catalog opened from the existing desktop Library. | Mutable library edits, sync/conflict policy, explicit multi-account model and rollback; actual Android/iOS archive exports and mobile catalog UI. |
| Stream provider music | Controlled generated WAV/Vorbis verified into the real desktop player. | Public provider playback resolution/authorization and successful end-to-end streaming are **not established**. Do not bypass provider denials or substitute counters/metadata for decoded audio. |
| Sign in, switch accounts, use private library | Legacy account paths remain the default. A separately opt-in desktop reorder planner matched 648 seeded occurrence selections. Mock authenticated responses exercised the real Kotlin writing path and native acknowledgement check; Rust receives only ordinals and categories. | Full sign-in and account switching, broader library operations and synchronization, secure storage, revocation and cross-platform lifecycle. Reorder fixtures do not establish real account parity. No live user accounts or tokens have been used. |
| Ship or merge | Fork-only draft with native/desktop/Android/Apple workflows. | Unfiltered original regression suites and supported-platform build/runtime/remaining product features must actually pass on the final revision. Intel SDK linking cannot replace an ARM iOS runtime. |

Deliberately excluded from rollout: overwriting the original Room DB, migrating
tokens, exporting private history/settings, signing into personal accounts,
or changing the default player. No such operation is necessary to try the
isolated supported paths. Keep upstream, main, releases, and deployments
untouched until the owner's separate full-parity criteria are met.

## Audit of every feature advertised by the original release
Source: [root README, original revision, lines 54–71](https://github.com/PastaHimself/Kakalist/blob/4d4df6beedfaaef8f2ce3409e75067096d0bf560/README.md#L54-L71).
The baseline below is the **advertised scope**, not a claim that every original feature works.
"Original only" means the old code remains present, not that a Rust release has passed its gate.

| Advertised capability | Rust release status | Evidence still needed |
|---|---|---|
| YouTube Music signed out / signed in | Partial anonymous search; controlled audio only. | Full authorized provider playback, account changes, failure recovery and local queue continuity. Mock credentials cannot prove this. |
| Android 7+, iOS 15+, Windows 10+, macOS 15+, Linux | Linux desktop paths demonstrated; all three Android API 35 emulator tests passed, including the real original MusicService and MediaController pause/seek/resume on synthetic local audio after native queue edits ([hosted run](https://github.com/PastaHimself/Kakalist/actions/runs/48423673758)). | Lowest-supported Android/iOS; signed-out real app lifecycle; ARM simulator; native app packaging and smoke on minimum Windows/macOS and Linux. |
| Material 3 Expressive | Original UI only; extra Rust experiment window is not Material UI parity. | Main navigation, player and accessibility semantics in a production build. |
| Discord, Last.fm, ListenBrainz | Desktop scrobble duration eligibility and backoff optionally run in Rust. Consent, account scope, queue persistence and external writes remain Kotlin. Discord unchanged. | Real-provider delivery, reconnect and multi-platform parity; no real credentials used in migration tests. |
| No ads | No new advertising code; not a verified provider-wide property. | Product/release review; do not turn this into work around provider restrictions. |
| Listen Together | Partial: optional desktop native conflict reconciliation for host queue occurrences, and guest seek/temporary-speed/no-op decisions. Role, room protocol, account, transport and session lifetime stay in Kotlin. | Real multi-client rooms, timing under jitter/disconnects, consent, participant controls and mobile integration. |
| Cast, F-Cast, SONOS, DLNA | Partial FCast v3 desktop framing, control and receiver-update policy; original sockets, discovery, proxy and other protocols remain. | Physical receivers and recovery across supported protocols; never cast a local path silently. |
| Backup and imports from 30+ clients / 6 services | M3U plus one v2/Room69 backup path. | Format inventory, fidelity/ownership, and failure fixtures per actual importer; no blanket "all supported". |
| Shazam recognition | Original only. | Permission/no-permission, recording lifecycle, denial, privacy and controlled fixtures. |
| Lyrics translation and romanization | Translation and romanization remain original-only. The desktop local-file path now imports bounded line-synced UTF-8 LRC with Rust and uses original timing/display state during playback. | Online sync, word timing, translations, romanization, mobile display and accessibility. |
| 15+ languages | Legacy translations remain. Experimental controls are English. | Translatable strings and layout, RTL/long-label/accessibility gates on the new surface. |
| Android and desktop video | Original only. | Decoded video/audio sync, transport and foreground/background lifecycle; audio fixtures are insufficient. |
| AI/explicit/SFW filters | Some existing blocklist behavior preserved through search/browse. | All filter modes through queue changes, autoplay, private/public sources and recovery. |
| Canvas artwork | Original only. | Permissions, artwork lifecycle, offline behavior and provider tests. |
| Player/thumbnail/miniplayer/background styles | Original settings retained; no Rust replacement proof. | UI settings parity, restart, theme and accessibility checks across targets. |
| Custom fonts/icons | Original only. | Platform settings, fallback and accessibility across supported OS versions. |

**Continuous desktop local journey:** a real Xvfb Library dialog imported generated M3U,
reopened its Rust snapshot after the source playlist was removed, selected the third occurrence
(including the same file twice), and produced byte-exact PCM through the original desktop file
resolver and FFmpeg decoder. A separate isolated JVM then exercised the **normal** dispatch callback through original PlayerState: duplicate selection, pause, seek, resume and stop, with non-silent PCM captured from a private virtual ALSA/Pulse device. No external network or physical hardware was used. In production
the callback enters the original PlayerState and refuses active remote playback. Missing media
blocks dispatch; an escaping path, remote URI or disguised manifest never becomes a playable queue.

## Release decision after the integration milestones
**This branch is not a full Rust rewrite. Do not enable it by default or merge it as a completed replacement.** At `8d062c5`, there were 1,759 tracked Kotlin source/test files and 32 Rust files (the original had 1,720 and zero). File counts are not a completion percentage. The decisive observation is ownership: a normal installed app starts in Kotlin, holds its queue and library/session state there, and can perform most operations with Rust entirely disabled. JNI policy ports and the separate Linux player are valuable test infrastructure; neither changes that fact.

| Runtime responsibility | Actual owner today | Required before calling it replaced |
|---|---|---|
| Offline native playback client | Rust owns its own playlist/library and control loop; external decoder/platform outputs audio. | A normal install and one supported app path, preserving restart, media identity, position, repeat, shuffle, stop and failure handling across platforms. |
| Product app, persistence and queue | Original Compose/Kotlin/Room, with explicit native import/queue feature paths. | A **single** Rust application core that owns a durable library and queue/session state for an entire supported journey, consumed by UI/system adapters rather than many independently toggled worker calls; atomic user-data migration, version downgrade/rollback, data-corruption and secrets isolation tests. |
| Discovery, authenticated catalogue, streaming | Partial signed-out native HTTP and media data-plane evidence. Original provider/auth paths remain. | Prove appropriate access to public content, seek/recovery/account isolation; an authorized test account is needed for real signed-in provider parity. No borrowing user sessions or access-control workarounds. |
| Integrations and presentation | Kotlin manages consent, account/session lifetime, original UI, foreground media services and main effectful calls. | Finish scoped runtime ownership before more leaf ports. Accessible navigation, localizations, background controls, artwork/lyrics/video filters, backup variants, connection-loss handling and private-data tests against the supported releases. |
| Packaging and physical/platform QA | Linux private desktop and API35 instrumented emulator are evidence; they are not Windows/macOS packages or any hardware certification. | Official build/upgrade/install/rollback on supported desktops and mobile versions; real device/audio/Bluetooth/cast receiver and account-dependent gates require explicitly available test hardware/accounts. No paid runners, distribution signing or live service claims from simulated tests. |

**Highest-value next build:** put a self-contained Rust offline library + playback service behind one versioned API rather than extending a thicket of environment variables. First make an installed Linux client do import → select a duplicate occurrence → play/seek → quit/relaunch/resume → fail safely on missing files, without Kotlin making the core decisions. Then reuse that same state/event protocol in the Android MediaSession and Apple audio-session adapters. Keep external-service/hardware validation in a separate evidence column; it must not stop work on deterministic paths, and cannot be marked done from fixtures.

### Offline application ownership checkpoint
The optional Rust native app now owns one complete saved-library listening session: selected occurrence (not track identity), ordered playback, confirmed local position, stop/close, explicit restart with matching media, and fail-closed handling of a replaced list or missing track. Closed/reopened real Linux processes with generated audio exercise this behavior, not just serialization. The existing Kotlin app is still the default product; mobile audio-session integration, store packaging, signed-in service parity and hardware listening/cast checks remain release gates. An iPhone simulator launch tests neither background audio nor physical-device output.

### Original desktop offline session (not a replacement app)
The same Rust service now owns the recoverable local listening state from the original desktop Library, not only the native X11 window. A full application launch on Linux is part of the gate: real original Main/Compose screen, normal file chooser, real Java Sound output in two separate processes, restored duplicate occurrence/paused position, independent PCM observation and ordinary application shutdown. Kotlin still owns desktop rendering, decoding and queue orchestration; Rust is the authority for the explicit saved offline session, not for general playback, online providers or global app startup. A private local ID must not seed a remote recommendations query. The service still needs mobile in-process integration and native OS background/audio route lifecycle checks. Enabling an arbitrary external binary from a user-facing Preferences entry was intentionally not added: safe executable discovery and packaging need to be established first.

### Android private Media3 session gate
The original Android Library and service have an opt-in route for user-selected, bounded private WAV copies. Rust owns the recoverable offline session through a stable integer-handle JNI API, not through Kotlin file serialization or a CLI. The release decision requires a *passing connected emulator run for the relevant head*, including separate pre/post-force-stop service processes; JVM tests alone establish JNI contract, not Android playback. No persistent external document permission is required or taken, and no Android cloud backup of media is intended. Account-backed media, physical devices, focus/route interruptions and OEM background survival remain open.

The inherited privileged PR declaration workflow reports startup failure *before a job*: GitHub's public-repository policy blocks its `pull_request_target` trigger. The proposed replacement enforces the existing visible declaration/placeholder rules using standard Python on `pull_request`, with no token permission, repository checkout, secrets or comment writes. A change on the PR branch does not retroactively fix the inherited base workflow. No repository-wide policy was relaxed.

### M28 — original iOS private WAV queue, opt-in (runtime gate required)
* The original Library has a native document-picker action only in a build linked with the Rust feature. It copies explicitly selected local WAV files into a private, backup-excluded directory, never persisting security-scoped bookmarks or source names. The ordinary account-backed library is unchanged. Private playback rejects sharing/scrobbling/Device Connect/Listen Together modes.
* iOS/Android now share one Rust command implementation for duplicate occurrence identity, cursor and atomic checkpoint. The C interface uses bounded caller-owned buffers; two fresh Linux C-ABI callers restored occurrence 3, paused at 3000 ms and rejected short buffers/stale handles. This is not Apple runtime evidence.
* A mandatory ARM simulator gate launches the actual app twice. Its debug-only fixture generates audio, removes the original pick, uses the original AVFoundation-backed controller to play/pause/seek, validates the on-disk cursor independently and requires explicit resume and clock progression in a second process. The harness seeds completed onboarding via launch arguments; it does not test manual picker interaction, audible speaker quality, background interruptions, physical iPhone/AirPlay or distribution signing. Treat simulator runtime as pending until the current fork check passes.
