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
| Cast, F-Cast, SONOS, DLNA | Original only. | Network device/interruption/stop handoff tests; never cast a local path silently. |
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
