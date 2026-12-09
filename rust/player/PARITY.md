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
