# Kakalist native player: offline playlists

**Release status:** [What works and what still blocks replacing the original app](PARITY.md).
This is a staged Rust migration, not a replacement for the Android, iOS or desktop app. The existing builds, library and accounts are untouched. The native command reads your M3U/M3U8, displays the tracks, and plays locally available audio in order. You do not need to sign in.

## Try it

From this directory, use Rust 1.85 or later. CLI playback needs FFmpeg's `ffprobe` and `ffplay` on PATH and a working audio device. The headless path needs no display; the optional Linux interface is built separately.

```sh
cargo build --release --locked
./target/release/kakalist inspect ./mix.m3u8
./target/release/kakalist play ./mix.m3u8
./target/release/kakalist play ./mix.m3u8 --start 3
./target/release/kakalist export ./mix.m3u8 ./normalized.m3u
```

For a small local example, put a WAV or MP3 next to a text file named `mix.m3u8`:

```m3u
#EXTM3U
#EXTINF:-1,Example artist - Demo
example.wav
```

Inspect prints a tab-delimited position, artist, title and original reference. Export writes a new file beside the original (so relative paths still point to the same files); it refuses to overwrite. Playback skips unavailable or unsupported entries, reports the track and the reason, attempts the remaining entries, and exits nonzero if any failed. Ctrl+C from the terminal stops the player. It does not fetch remote tracks. Absolute paths and local file URIs are accepted when they resolve within the playlist directory. Use `--allow-outside` only for a playlist you trust if media live elsewhere.

## Persistent local library and Linux window

```sh
cargo run --locked --bin kakalist -- library import ./mix.m3u8
cargo run --locked --bin kakalist -- library list
# Take the ID from either command:
cargo run --locked --bin kakalist -- library inspect ID
cargo run --locked --bin kakalist -- library play ID --start 2
cargo run --locked --bin kakalist -- library export ID ./copy.m3u
# X11/XWayland, fontconfig and a readable TrueType sans font required:
cargo run --locked --features x11-ui --bin kakalist-ui
```

Click **Import** or press **I**, paste/type an absolute playlist path, then Enter. Select a playlist or track by clicking; left/right switches playlists and up/down switches tracks. Enter or **Play** plays from that track; Esc or **Stop** ends playback. Closing the window terminates the player and its decoder children. You can also launch `kakalist-ui --import /path/to/mix.m3u8`. This is an early native Linux window, not a port of the Compose UI: no native Wayland, accessibility tree, IME, file chooser, pause, seek, browse-by-artist, or system media integration yet.

Imports snapshot the **playlist bytes**, not its media. Removing the original M3U does not remove its library entry; deleting a referenced audio file produces a playback error. The playlist's original parent remains the base for relative paths. Reimporting the same path replaces its saved snapshot; differently located same-name playlists stay separate, and repeated tracks remain in order. Linux defaults to `$XDG_DATA_HOME/kakalist-rust` or `~/.local/share/kakalist-rust`; set `KAKALIST_LIBRARY_DIR` to an absolute private directory to isolate a profile. Never set it to the Kotlin app's data directory. On Unix the profile rejects group/world permissions and symlink snapshot files. Snapshots are versioned; writing uses a validated temporary file, file sync, rename and on Unix directory sync. No media or directories are deleted and there is no account/database migration. Filesystem durability depends on the OS/filesystem.

## Format compatibility

The import follows [UniversalPlaylistParser](../../shared/src/commonMain/kotlin/com/metrolist/shared/playlistimport/UniversalPlaylistParser.kt); the normalized export follows [CollectionExportFormat](../../shared/src/commonMain/kotlin/com/metrolist/shared/utils/CollectionExportFormat.kt). The Rust reader accepts UTF-8 and BOM-tagged UTF-16 (plus the Kotlin first-ASCII-character heuristic for BOM-less UTF-16), rejects malformed encodings, and honors the Kotlin size and track-count limits. Order, repeated references, display titles, artists, and fractional EXTINF durations survive export and reimport. Two fork-compatible comments carry important intent: `#METROLIST:TITLE-ONLY` prevents accidental splitting of track titles, and `#METROLIST:ARTIST-LENGTH:n` counts UTF-16 code units, not UTF-8 bytes. A supplementary-plane character therefore counts twice. The fixture exercises both annotations. Normalization is not a byte-for-byte backup: comments and directives outside this documented track metadata are not exported. Do not use it to normalize HLS manifests.

The player supports common single-file local audio containers. It intentionally does not resolve provider IDs, remote streams, Android content URIs or nested/network playlists. Such references are preserved in exports. Paths, not URLs, preserve literal `+` characters. A `file://` URI percent-decodes UTF-8 once.

## Tests

```sh
cargo fmt --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked
cargo test --locked -- --ignored  # includes real ffprobe/ffplay with SDL dummy audio
```

The integration test generates two PCM WAV files. It checks continued playback across corrupt, missing and remote entries and seeks to a position in the queue. Dummy output exercises the decoder and the backend exit contract, not physical speakers. Device, lockscreen, background playback and platform-specific integration are unverified.

For the graphical smoke test on Linux, install Xvfb, xauth, xdotool, fontconfig, a TrueType sans font and FFmpeg, then run:

```sh
cargo build --locked --features x11-ui --bin kakalist-ui
xvfb-run -a python3 scripts/smoke_x11.py ./target/debug/kakalist-ui
```

The test uses an isolated virtual display, dummy audio, and a temporary private library, never the current user’s library or screen.

## Migration boundaries

| Area | This PR | Before replacing the Kotlin path |
| --- | --- | --- |
| Playlist import/export | Offline M3U track order, label disambiguation, encoding, references, normalized UTF-8 export | Differential corpus from both clients; CSV/JSON/plain text and provider imports; platform URI resolution |
| Playback | Rust owns queue order, start position, per-track errors and continuation; FFplay handles audio on the desktop host | Interactive transport, seek within a track, audio focus and interruption, real-device platform media sessions |
| Library | Independent, versioned private snapshots; no production DB reads or writes | Lossless migration/rollback against Room fixtures; search, library editing and accessibility |
| Online/account features | No network and no credentials | Signed-in/anonymous playback, sync, downloads, lyrics and settings with parity evidence |
| Distribution | Optional native CLI and Linux X11 desktop window; unchanged existing Gradle and Xcode targets | Desktop audio/packaging and Android/iOS adapters, end-to-end builds and playback on supported devices |

A desktop frontend can call `Playlist::read` and `play_queue`; the parser does not depend on FFmpeg or the UI. Replace the `AudioOutput` adapter for other hosts rather than invoking FFplay on a phone. For Android/iOS, add a versioned FFI surface to exchange owned track metadata and dispatch playback to the platform media session. Do not wire an experimental adapter into the existing app until import fixtures, persistence recovery and playback lifecycle tests pass on that target.

## Opt into Rust parsing in the existing desktop application

Build the **CLI**, not the X11 utility: `cargo build --release --locked --bin kakalist` in this directory. Set `KAKALIST_RUST_PLAYLIST_BIN` to the absolute path of this executable in the environment of the existing desktop app, then launch the desktop app normally. In Settings → backup/restore → import a file, choose an M3U or M3U8. The existing file picker, destination picker, Kotlin YouTube-id parsing, local-media checks, and database workflow remain in place; Rust reads only the selected M3U and returns its ordered references and optional display labels. The opt-in does **not** copy a playlist into the separate Rust library. Unset the variable and restart to revert. Other file formats always follow the Kotlin path. A missing or incompatible configured binary raises the existing import error, never a partial import or silent fallback. Only configure a **trusted executable** you built; it runs with your account's privileges.

**Versioned interface.** `kakalist bridge-m3u-v1 FILE` produces an 8-byte marker (hex `4b 4b 4d 33 55 01 0d 0a`), then a big-endian u32 record count. Each record contains a u32 byte length and UTF-8 reference, a one-byte label flag (0 = missing, 1 = present), followed if present by two length-prefixed UTF-8 strings, artist then title. Kotlin rejects malformed lengths, invalid UTF-8, protocol/version mismatch, unreasonable counts and trailing data. A failed process/timeout discards all decoded records. No playback, data store or remote lookup is part of this contract. The same framing is usable by future in-process Android/iOS adapters; **no mobile bridge or mobile build is claimed**. The compatibility corpus is finite, not proof of universal equivalence (e.g. Rust rejects embedded NUL references).

Real JVM/reference-parser smoke (JDK 25, from this directory):

```sh
cargo build --release --locked --bin kakalist
scripts/smoke_jvm.sh ./target/release/kakalist
```

Optional `KOTLINC=/absolute/path/to/kotlinc` uses an installed compiler instead of the repository Gradle distribution's Kotlin compiler. For the complete desktop application import test, set `KAKALIST_TEST_RUST_BIN` to the absolute binary path and run `./gradlew :desktopApp:jvmTest --tests '*DesktopRustPlaylistImportTest'` at the repository root with the normal application build prerequisites.

## Desktop provider search experiment (separate opt-in)

Set `KAKALIST_RUST_SEARCH_BIN` to your absolute trusted `kakalist` executable and restart the desktop application. Unset it to revert. This is the existing search screen, **not** a new catalog: the repository still performs the provider HTTP request, metadata parsing, history rules and blocking checks. Rust plans which ordered results survive deduplication (first occurrence wins) and episode-only filtering. It also prevents reusing an already-consumed pagination cursor. Album, artist, playlist and other categories are not assumed to be playable songs. Original typed items, metadata and click actions stay with the app. Normal search summary, suggestions and immediate link navigation are unchanged. A native error, invalid executable, corrupt result, missing category or timeout falls back to Kotlin without discarding the user's search; cancellation is never interpreted as a successful fallback.

The local v1 subprocess receives only candidates' public IDs, episode flags and three booleans (episode-only, next cursor exists, cursor repeats). It **never receives** a query, raw provider JSON, cursor value, cookie, account header, stream URL or file path. A migration validation pass checks native-selected positions against the source list before application use; this intentionally trades speed for safety and makes no performance claim. The Rust planning core has no network dependency. A play-click handoff is not proof that the provider delivered playable audio.

For a reproducible provider-fixture → repository → native planner → desktop play-click test, use:

```sh
# Repository root, with the app's pinned submodules checked out:
export KAKALIST_TEST_RUST_BIN="$PWD/rust/player/target/release/kakalist"
./gradlew :desktopApp:jvmTest --tests '*DesktopRustSearchTest.providerPageToActualClickHandoff' \
  --tests '*DesktopRustSearchTest.invalidResultsAndFailuresFallBackButCancellationPropagates'
```

The separate live probe is **optional**: add `KAKALIST_TEST_ANONYMOUS_SEARCH=1` and select `*DesktopRustSearchTest.liveSignedOutProviderResultCanReachClickHandoff`. It requests one neutral search through a fresh client, with in-memory settings, no user credentials/database, no tracking write and no account fallback; an unavailable service is reported as a failure, not replaced by a fixture.

## Native anonymous first-page transport (optional)

```sh
cargo build --release --locked --features native-http --bin kakalist
export KAKALIST_RUST_ANON_SEARCH_BIN="$PWD/target/release/kakalist"
```

Launch the existing desktop app with that environment, signed out, search-history recording off, then explicitly select **Songs**. This switch is independent of `KAKALIST_RUST_SEARCH_BIN` (page planning). Rust makes the HTTPS request itself, using the pinned client’s public version and the active language/region. Only first-page anonymous Songs searches qualify. Logged-in, history-recording, other-filter and continuation requests use the existing transport. Unset the variable and restart to revert.

The executable accepts no host, API key, cookies or auth arguments. Its environment is erased (Windows retains only SystemRoot); the only configured endpoint is YouTube Music's HTTPS search, and redirects are disabled. It accepts bounded query/locale/version fields from stdin and never logs the response or query. Known Songs shelves are reconstructed from an allowlist of public display/playback metadata and a page cursor; the private raw HTTP response, response context, visitor data, menus/feedback tokens and telemetry are not returned. Unrecognized page layouts or ordinary transport failures fall back to the existing signed-out search instead of dropping rows. HTTP 401/403/429 is never retried through another transport. This interface is experimental; YouTube Music’s internal search shape is not a promised public API. Never claim authenticated support or audio playback from search results.

Deterministic app tests cover eligibility/fallback, cancellation, suppression of retry after denial, and the empty subprocess environment. A separate, intentionally opt-in smoke runs a real Rust HTTPS search with the Kotlin HTTP engine **replaced by a test engine that fails any invocation**:

```sh
# Repository root, offline/isolated application profile recommended
KAKALIST_TEST_RUST_BIN="$PWD/rust/player/target/release/kakalist" KAKALIST_TEST_ANONYMOUS_SEARCH=1 \
  ./gradlew --no-scan :desktopApp:jvmTest --tests '*DesktopRustSearchTest.liveNativeHttpsSearchWithoutKotlinNetworkOrCredentials'
```

**Dependency review (2026-12-09).** New HTTP/JSON direct crates are pinned (Ureq with rustls/web PKI roots, serde_json); all resolved versions are locked. A public OSV exact-version query over the 93 locked registry packages found one existing, GUI-only unmaintained parser advisory, [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html), via fontdue → ttf-parser. It affects the optional local-system-font GUI path, not the HTTP stack. This is not a clean whole-app security finding or a guarantee of no vulnerabilities. No advisory was suppressed.

**GUI follow-up:** Replaced fontdue and ttf-parser with pinned swash 0.2.10 (skrifa/read-fonts), using only installed system fonts. The old transitive parser is absent from the complete lockfile. An exact-version OSV recheck of all 95 resulting registry packages on 2026-12-09 returned zero matches; this is a point-in-time result, not an assurance of no vulnerabilities. A rendered-mask regression and actual isolated X11 import/play/stop/close smoke guard the change.

## Experimental desktop public-audio byte ranges

The desktop player's **existing direct-resource branch** can delegate retrieval of an individual byte range to Rust. This starts *after* a direct media resource URL and content length have been selected. It does not resolve YouTube streams, change which songs appear, provision an account, grant rights, or replace FFmpeg/audio output.

Build `cargo build --release --locked --features native-http --bin kakalist`; give the existing desktop application `KAKALIST_RUST_PUBLIC_MEDIA_BIN=/absolute/path/to/kakalist`. Unset it and restart to revert. Production supports only clean HTTPS static paths on `upload.wikimedia.org/wikipedia/commons/` and `download.blender.org/peach/`, with public IPv4 delivery. No private IP, loopback, query, credential, custom header or redirect is forwarded. No extra catalog or automatic online probe is enabled. Ordinary provider-signed URLs remain on their existing route. No audio samples are packaged.

The subprocess receives only the unsigned URL and bounded start/end indices over stdin and has no inherited account environment. It validates TLS, origin and bytes (206, Content-Range, total length, finite payload), and can read a maximum of 4 MiB per invocation. Seek, current position, caches, decoding and the player session remain in the existing app. Malformed/unavailable native output falls back to the existing data path; an explicit native denial/redirect is terminal for that range (no Location follow or credential renewal). Cancellation terminates the child. Process-per-range overhead is intentional at this experimental stage, not a throughput improvement claim.

### Reproduce the offline playback gates

```sh
cd rust/player
cargo build --locked --release --features native-http --bin kakalist --example range_fixture
cd ../..
export KAKALIST_TEST_RANGE_FIXTURE="$PWD/rust/player/target/release/examples/range_fixture"
./gradlew --no-scan :shared:rustPublicMediaTest \
  --tests '*controlledSourceFeedsRealPlayerAndProducesPcm' \
  --tests '*refusalInvalidRangeAndCancellationStayBounded' \
  --tests '*generatedVorbisWithIndependentFileAndBothRangeControls'
```

These require a normal desktop FFmpeg/JNI environment and a system ffmpeg with the libvorbis encoder. The separate, non-installed test executable accepts one fixed fixture path on IPv4 loopback; the production executable never permits it. The test generates its own original WAV and Vorbis. WAV: byte-level seek/EOF, complete decoded PCM, and the production AudioPlayer plays to completion through a recording JavaSound sink (not physical speakers). Vorbis: file, in-memory, Kotlin HTTP range, and Rust HTTP range decoder controls plus the system FFmpeg duration. These tests make no public requests.

### External compatibility is a distinct, open gate

A signed-out public player probe for the [Blender Foundation's openly licensed film](https://peach.blender.org/about/) offered no playable direct audio; no profile switching, credential requests, token derivation or streaming workaround was attempted. Separately, genuine HTTPS 206 responses were obtained for [Pracchia-78's public-domain calibration tone](https://commons.wikimedia.org/wiki/File:440_Hz.ogg), but complete live app decoding was not confirmed. An unexpected duration and a subsequent rate limit remain unresolved. The strict opt-in `optionalLicensedPublicToneThroughProductionTransport` diagnostic is not part of CI, does not weaken its duration/frequency expectations, and should **not** be retried while rate limited. These qualified results are not evidence of YouTube playback, general public-host compatibility, audio on real hardware or mobile support.

**Aggregate status:** On the development Linux host, the ordinary shared desktop test aggregate also runs peer-device discovery and did not pass. The unchanged fork baseline `4d4df6beedfaaef8f2ce3409e75067096d0bf560` independently reproduced `LocalDeviceServerTest.startsOnAnEphemeralPortAndReleasesIt` failing with `UnsupportedAddressTypeException`. This isolates one pre-existing host-specific failure, not all aggregate failures, and does not waive the full release gate.

## JNI: bounded in-process playlist parsing (desktop JVM / Android opt-in)

The optional `kakalist-playlist-jni` library reuses the same Rust M3U parser and v1 record encoding. Its one JNI entry accepts a JVM-managed byte array (at most 4 MiB before Rust copies it) and returns a JVM-managed byte array (at most 8 MiB with a bounded writer). It exposes no native handles, allocations to free, file operations or network. JVM input and reply are copied rather than pinned during parsing. Rust panics are contained and errors become exceptions, not process exits. Kotlin handles unavailable/rejected/malformed native output by using the existing parser. The Rust core still forbids unsafe code: the small JNI crate uses safe typed JNI APIs and a scoped lint allowance for the exported name, not an unchecked JNI buffer. The Kotlin adapter keeps the current record validation, app reference resolution, destination, and Android content-provider/file restrictions.

**Desktop:** from this directory, run `cargo build --release --locked -p kakalist-playlist-jni`. Point `KAKALIST_RUST_PLAYLIST_JNI_LIB` at the absolute platform dynamic library, not the `kakalist` executable. Launch the ordinary desktop import UI. If both JNI and the subprocess are configured, JNI is preferred for eligible inputs; if JNI rejects a small or large file the Kotlin reader handles it. Unset JNI to return to the previous default or explicitly selected subprocess engine. No native library is auto-discovered in playlist folders, network paths or the current directory.

**Android:** no dynamic download, user-supplied URI library load or force-enable setting. The default app remains Kotlin. On a Linux/macOS build host with Android SDK 37.2, NDK 30.0.16248370, CMake 4.1.2 and a Rust toolchain, run from the repository root:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
# The destination must not exist; the script refuses to overwrite it.
rust/player/scripts/build_android_jni.sh "$PWD/build/kakalist-jni"
./gradlew --no-scan :androidApp:assembleDebug :androidApp:assembleDebugAndroidTest \
  -PkakalistRustPlaylistJni=true "-PkakalistRustJniLibDir=$PWD/build/kakalist-jni"
```

The opt-in build packages locally built arm64-v8a and x86_64 libraries. Its instrumentation case sends an original UTF‑16 playlist through the existing ContentResolver import with no personal storage or account; it checks an inaccessible file reference is still rejected. The independent hosted Android gate checks APK contents and runs that test on a disposable x86_64 emulator. Source wiring or a Linux JNI test alone do **not** show that Android works. The development VPS has no Android SDK or emulator and its attempted app build stopped at SDK discovery. Check the Android workflow on the exact PR head for build/device status. No physical phone, iOS bridge, Android audio or background playback is claimed.

The desktop JUnit parity gate requires a non-null *native* parse (no unnoticed fallback), then compares real picker output against Kotlin for UTF-8, UTF-8 BOM, UTF-16LE/BE with BOM, emoji, non-Latin labels, duplicate entries, bounds, non-M3U and missing-library behavior. The `jni` dependency is pinned to 0.21.1; a point-in-time exact-version OSV query for all 117 locked registry packages matched no published advisories. This is not a security guarantee.

## C ABI for Apple and foreign runtimes

`capi/include/kakalist_playlist.h` is the versioned C contract. The caller owns the input bytes and an initially zeroed `KakalistPlaylistReply`. A successful parse transfers an immutable read-only buffer (at most 8 MiB); copy/read it before calling `kakalist_playlist_free_v1` on the same struct. Never free it with the platform allocator, copy ownership, or modify its pointer/length. Release clears the struct so the same cleared slot can be freed again. The native parser neither writes the input nor opens files, URLs or accounts. C reports distinct statuses for invalid arguments, bounds, input rejection and caught panic. C pointers must be valid; no C library can safely inspect an arbitrary caller pointer. JNI and C share one bounded Rust parser and Kotlin record-decoder contract.

**Linux C reproduction:** `cargo build --release --locked -p kakalist-playlist-c && scripts/smoke_cabi.sh target/release`. An independently compiled C consumer covers 1,000 allocate/parse/release cycles, exact UTF‑8 labels and duplicate ordering, an occupied slot, null pointers, oversize and bad input. This is a C consumer test, **not** an Apple device test.

**Apple:** the existing import UI calls the platform wrapper before its unchanged `importableTracks` policy. Default builds choose the existing Kotlin parser and do not link the Rust library. An explicitly enabled build uses Kotlin/Native C interop with the platform-specific Rust static archive; input is pinned just for parsing, output is copied before releasing in a `finally` block. On an ARM Mac with Xcode and the relevant iOS simulator runtime:

```sh
# From repository root
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
rust/player/scripts/build_apple_playlist.sh "$PWD/build/kakalist-apple"
export ORG_GRADLE_PROJECT_kakalistRustIosPlaylist=true
export ORG_GRADLE_PROJECT_kakalistRustIosLibDir="$PWD/build/kakalist-apple"
./gradlew --no-scan :shared:iosSimulatorArm64Test --device "$SIMULATOR_UDID" --tests '*IosRustPlaylistTest*'
```

The fork's separate public macOS workflow builds both device/simulator archives, runs the iOS import contract on a disposable simulator, and attempts to build and launch the actual app there with distribution signing disabled. One does not prove the other. Until the exact workflow head passes, Apple runtime compatibility remains **unverified**. There is no physical-device signing/deployment, App Store release, Rust audio session, or background playback in this stage. Remove the two properties to revert.

Local cross-build evidence: the device and simulator archives each contained 361 ARM64 Mach-O objects. Their recorded target platforms were exclusively iOS (2) and iOS Simulator (7), respectively. Both opt-in Gradle definition generators ran with these archives. This verifies target separation and packaging inputs, not linking the app or running it on Apple hardware.

## Opt-in: occurrence-aware Rust queue edits (desktop playback state)

The existing desktop player's main `PlayerState.queue` can use Rust for move, reorder and remove-with-successor plans. An occurrence means a specific queue entry, not a song ID: five entries with the same ID are still five independent positions. Kotlin retains the actual entries and immutable published state, the original unshuffled list, undo identity and side effects. Rust receives only occurrence indices and current selection; no audio, IDs, file paths or playback/account state. No background thread, network or playback start is introduced. Playlist loading and playback queue editing are *separate* opt-ins.

1. Build the ordinary shared JNI library: `cargo build --manifest-path rust/player/Cargo.toml --locked --release -p kakalist-playlist-jni`.
2. Before starting the desktop application, set `KAKALIST_RUST_QUEUE_JNI_LIB` to the absolute trusted library path (Linux: `rust/player/target/release/libkakalist_playlist_jni.so` below the checkout). Do not use downloaded native code from a playlist. If also enabling JNI playlist import, use the same library.
3. With a local queue containing repeated songs, move the second occurrence, reorder the list, remove the current occurrence and undo. The selected occurrence, not just the title, should be preserved exactly as with the Kotlin implementation.
4. Unset the variable and restart to revert. Missing library, old ABI, invalid response or queues above 100,000 entries use the previous Kotlin logic. There is no migration of stored state, Android or iOS queue ownership, shuffle randomization, player engine, notification service, or media-key handling in this stage.

To reproduce the differential run with the actual native library: set `KAKALIST_TEST_PLAYLIST_JNI` to that absolute library, then run `./gradlew :shared:rustQueueParityTest`. The fork job requires one completed, non-skipped JVM test. It applies the same seeded edit sequences to the original and native-backed queues and checks occurrence keys, selection, shuffle/original ordering and undo after each edit.

### Android Exo player queue
`-PkakalistRustQueueJni=true` independently enables the Rust planner in the `ExoPlaybackPlayer` that `MusicService` constructs. Pass `-PkakalistRustJniLibDir=<verified directory>` exactly as for playlist JNI. The two flags are independent and both default off. Android loads only its packaged library; no user URI or path is used. Service/session callbacks, audio engine, track resolution, undo objects and foreground lifecycle remain Kotlin/Media3.

The fork's device gate builds app and test APKs, checks native exports/ABI packaging, and requires two instrumented tests on fresh x86_64 Android: the ContentResolver playlist path and the actual Exo player with duplicate occurrences. The latter loads synthetic queue entries **without preparing or starting playback**, asserts three successful native edit callbacks, exact selection and no playback request, and releases the player on the main looper. This is an in-process test of the real service-owned player class, not a foreground-service, physical-device, media-key, or audio-output certification.

## Room saved-library import (offline native catalog)
This optional CLI feature migrates saved music metadata into a named, separate Rust-owned SQLite catalog in the same private profile as the offline M3U library. It never changes the Kotlin database or replaces an existing catalog. It is not account sync or a full backup restore.

```sh
cd rust/player
rustup toolchain install 1.89.0 --profile minimal
cargo +1.89.0 build --locked --release --features room-library --bin kakalist
target/release/kakalist library room version
target/release/kakalist library room import my-library /path/to/my-own-exported-song.db
target/release/kakalist library room list
target/release/kakalist library room playlists my-library
target/release/kakalist library room tracks my-library PLAYLIST_ID
target/release/kakalist library room song-detail my-library SONG_ID
target/release/kakalist library room song-artists my-library SONG_ID
target/release/kakalist library room album-tracks my-library ALBUM_ID
```

**Input:** use only your own closed, exported standalone Room v69 database (matching checked-in schema identity). Do not point at the active application database. Unsupported versions, live WAL/journal sidecars, symlinks, invalid field types, oversized inputs and unresolved relationships fail rather than migrating partially. No other version is inferred. An owner-only Unix profile is required; Linux is tested. This does not import ZIPs, downloads or actual audio.

**Included:** explicitly saved/liked songs, bookmarked playlists, saved/bookmarked/liked albums, bookmarked artists and metadata required by those songs/playlists/albums. Song ID/title/liked flag/duration/direct album hint; artist/album/playlist ID and display label; ordered song–artist, album–artist, song–album relationships; duplicate playlist occurrences with their own persistent IDs in original `(position,id)` order. A direct album ID with no matching source album remains a hint, not fabricated album metadata. The on-disk catalog has an independent application ID and format version 1. CLI browse commands emit JSON arrays, preserving Unicode and escaping control characters.

**Excluded:** tokens, cookies, pending account operation fields, endpoint parameters, timestamps, listening/search histories, playback position, cached-only/recommended records, URLs/artwork, custom metadata overrides, settings and media files. Only fixed projected columns go through Rust; raw database pages are never copied into the target. Imports are bounded to 512 MiB source / 750,000 source catalog rows / 250,000 output rows / 64 MiB text, with native query deadlines. Use only trusted exports, not arbitrary files.

**Publication:** validate the source and write one private staging database inside a transaction; enforce foreign keys; close and sync; publish through a same-directory non-overwriting hard link. On ordinary validation failure no named partial catalog is left. A killed process can leave an unlisted staging file. An existing catalog is never overwritten. To retain two snapshots use two names; the native M3U library is unaffected. Browsing ownership, mobile native UI and playing remote song IDs remain separate parity gates.

**Compiler/security:** the existing player, JNI, C and HTTP/X11 features retain Rust 1.85. The optional catalog feature requires Rust 1.89 for pinned `rusqlite 0.43.0` / `libsqlite3-sys 0.40.0` (bundled SQLite 3.54.1), with an explicit minimum-engine guard before external file opening. This was chosen instead of the older compiler-compatible binding because of [upstream SQLite fixes for crafted databases](https://www.sqlite.org/cves.html). Query-only source, no extensions or user SQL, schema checks, bounds and a modern engine reduce risk, not eliminate it. The separate fork CI gate runs full-feature lint/tests and `python3 scripts/smoke_room.py target/release/kakalist` using the real schema and entirely synthetic records. No personal catalog is required for tests.

## Real local desktop transport (optional X11 window)
Build the existing window with `cargo +1.85.1 build --locked --release --features x11-ui --bin kakalist-ui`. On Linux with X11, a working audio output and **mpv** installed, launch:

```sh
KAKALIST_NATIVE_TRANSPORT=1 target/release/kakalist-ui --import /path/to/local.m3u
```

Enter starts the selected occurrence. Space pauses/resumes; J and L seek backward/forward two seconds; P and N select the previous/next occurrence; Escape stops. Pressing P on the first track restarts it. The status shows output-reported position, duration and decoded sample rate. Press R to explicitly restore the last confirmed saved session. Native transport is now the default **only in this optional Rust window**; set `KAKALIST_NATIVE_TRANSPORT=0` to retain its previous ffplay path.

Rust owns the selected occurrence, queue progression/EOF, paused intent, seek target/confirmation, generations, cancellation and failures. mpv decodes and supplies the OS audio sink/position; a reported playhead is **not** a sample-accurate DAC timestamp. Loading or failed media is never counted as successful output. Repeated identical media paths remain separate occurrences. Each occurrence has a separate backend process and owner-only local IPC directory; stop/close kills and reaps that process, including a paused or unresponsive backend. This route accepts canonical local WAV/FLAC/Ogg/MP3 files only under the selected playlist directory; no URL playlists, configuration files, scripts, automatic sidecars or network provider are passed to mpv. Unknown containers leave the original mode available.

For CI, `xvfb-run -a python3 scripts/smoke_transport.py target/release/kakalist-ui` operates the actual window and real mpv decoder against generated audio using a null output. It verifies an observed pause, position freeze, two-way seek, actual progress after resume, previous/next between duplicate occurrences, natural EOF advancing to another sample rate, errors, backend death, explicit stop, window close and absence of leaked descendant processes/private sockets. Physical speaker output, Bluetooth, macOS, Android foreground services and iOS background playback remain distinct gates; these tests do not certify them.

### Opt-in native saved-catalog browser inside the original desktop app

The **Library → Browse Rust catalog** button appears only when both
`KAKALIST_RUST_CATALOG_BIN` (absolute trusted executable built with
`room-library`) and `KAKALIST_RUST_CATALOG_DIR` (existing absolute private
Rust library directory) are explicitly supplied to the desktop app.
No environment variables means no new button and the original Room path.
Press the button, select a previously imported catalog, and open a playlist
to see its ordered occurrences, songs to see artists, or albums to see their
tracks. Back and page controls are keyboard accessible. The browser neither
opens the original database nor imports, synchronizes, or plays anything.
No original account or database is needed; test samples are synthetic.

The versioned stdin/stdout command `bridge-catalog-v1` accepts only fixed
read-only projections, with 1–64 results per page, four string columns per
row (occurrence key, target entity ID, label, detail), bounded byte counts,
and explicit private root. The app queries only on request, clears the child
environment apart from the chosen library, and kills stale/closed queries.
No general SQL, raw database path, URL handler or account fields cross the
interface. The desktop integration test drives the same modeless dialog
factory as the Library button under Xvfb; it does not certify a full app
startup, renderer accessibility review, playback, mobile library UI, or
bidirectional migration.

### Android platform playback gate (not native Android decoding)

The ephemeral Android-35 test starts the original debug app and binds the
actual MusicService, edits duplicate occurrences with its opt-in Rust queue,
then connects a real Media3 controller to the service token. Its only input
is a six-second tone generated on the device; the gate disables the emulator's
external network before starting instrumentation. It requires a ready decoder,
advancing playhead, paused position, seek while paused, resumed progress and
stop. The existing Android service/ExoPlayer still own OS media sessions,
audio focus and decoding. This test is skipped outside an explicitly marked
disposable emulator; the hosted gate rejects skips. Do not interpret test
source or APK compilation as a passing device run or a background/physical
lock-screen playback test.

### Import saved music directly from a current app backup (optional, Unix)

Build with Rust 1.89+ and `--features room-library`. Keep your backup private.
Choose a new catalog name; the source archive and existing catalogs are never
replaced. Point the existing desktop Library's optional browser at the same
private Rust profile after import:

```sh
KAKALIST_LIBRARY_DIR=/absolute/private/profile \
  /absolute/path/to/kakalist library room import-backup my-music /absolute/path/to/export.zip
```

Supported here: official format 2, Room v69 identity, exactly the three
top-level entries written by current Android, desktop and iOS exporters.
The Kotlin serializer omits a default `formatVersion`; the reader accepts this
as 2. The desktop gate uses the **unchanged real app backup writer**, with a
synthetic v69 database and in-memory test settings. Other platforms' manifest
variants have synthetic fixtures, not end-to-end OS export certification.
Stored/Deflated compression and duplicate playlist occurrences are supported.
Limits are intentionally stricter than the original restore tool: standalone
non-WAL SQLite at most 128 MiB, settings metadata at most 10 MiB, manifest
64 KiB, archive at most 139 MiB. Noncanonical ZIPs, names/links, duplicate
headers, inconsistent sizes, unsupported platforms/schemas or corrupt input
fail without publishing a partial catalog. A failure never falls back to a
broader restore or raises the limits.

This is **not a restore of accounts, settings or listening history**. No paths
from the ZIP are extracted. The excluded settings member is never inflated.
The database is decoded once into transient process memory for a defensive
read-only SQLite projection; only sanitized saved-library rows reach disk in
the private atomic catalog. This is not a protected-memory/anti-swap guarantee.
The full source DB remains private inside the caller's original backup.

Archive parsing uses pinned zip 9.9.0 with only Deflate support, and the
existing bundled SQLite version's size-bounded read-only deserialization.
On 2026-12-09 an exact-version OSV check of all 144 locked registry packages
returned no advisory matches. That is point-in-time dependency evidence, not
a guarantee. The original unfiltered JVM and shared suites remain separate
required gates; passing the synthetic migration checks cannot override them.

### Signed-out filtered search and continuations (experimental protocol v2)

The same default-off desktop setting now supports all nine existing filtered
tabs when the provider returns a supported responsive shelf. This is the
original filtered search, parser, blocklist and click-to-queue path, not
generic browsing or authenticated playback. Unsupported layouts go through
the existing client rather than being silently emptied. Queries never carry
cookies, auth headers, account IDs or saved visitor data to the native worker.
The original account/history path is unchanged for non-native cursors.

The fixed endpoint and filter parameters match this checkout. For a native
second page it sends the cursor only as the pinned API's separate `continuation`
and `ctoken` query parameters with a public context body. The desktop process
only accepts cursors it issued itself, bound to exact query/filter/release/
locale. The UI receives random handles, not untrusted provider values;
repeated tokens map to the same handle for the existing cycle detector.
The 64-entry in-memory table binds a hash of the query context, not stored search text. Handles expire in five minutes and clear on signed-in/history-enabled search; expired or cross-scope
handles fail closed and require starting a fresh search. A retryable ordinary
failure may use the original Kotlin transport with the resolved cursor only
in the same anonymous context. HTTP 401/403/429 is never retried through an
alternative engine. No media/data or private fields are logged.

### Public browse (separate, opt-in first pages)
Set `KAKALIST_RUST_PUBLIC_BROWSE_BIN` to the absolute executable built with
`cargo build --release --locked --features native-http` to try it in the
original desktop Browse screen. This path only considers signed-out Charts
and New releases roots with **no** arbitrary params. Account-aware or private
pages, multiple tabs, navigation requiring opaque params, filters, continuations
and unsupported renderers remain entirely on the original client. A refusal
(401, 403, 429) is never retried via another client. Kotlin still owns the
existing section/item/domain parsing and blocked-content policy. No signed-in
browse, recommendations, general artist pages, or complete catalog parity is claimed.

### Account playlist reordering (opt-in, no native authentication)
`KAKALIST_RUST_PLAYLIST_POLICY_JNI` selects the **absolute path** of the
built `kakalist-playlist-jni` library for desktop playlist drag/reordering.
Rust sees only a bounded permutation and selection of ordinal positions, not
track IDs, playlist IDs, set-video IDs, cookies, titles or a response body.
Kotlin validates the proposed moves against the requested order before resolving
occurrence IDs. Kotlin alone applies the account/editability rules and sends an
explicit existing action. A Rust check of the normalized acknowledgement can veto
but cannot promote failure to success or resend the write. For a missing
native library, the original Kotlin behavior remains. Synthetic mocked
authenticated tests are not live account, library synchronization or permission parity.

### An everyday desktop flow: local M3U → Rust library → original player
Use a dedicated owner-only directory (`mkdir -m 700 /absolute/path/to/profile`).
The optional **Library → Local playlists (Rust)** entry is shown only when
`KAKALIST_RUST_OFFLINE_DECK_BIN` points at a native binary built with
`--features native-http` or `--features room-library`, and
`KAKALIST_RUST_CATALOG_DIR` points to that existing directory. These builds
share JSON support; the local workflow does not contact a provider. Import a
local M3U/M3U8, reopen it later and choose a specific track occurrence. Reimport
of the same file atomically replaces its snapshot. Source playlists can be removed
after import; the underlying media must still exist. This view accepts up to
512 occurrences and a private directory with up to 512 saved snapshots.

This initial workflow accepts signature-checked standalone WAV, FLAC and Ogg/Opus
within the playlist directory, never a URL or an escaping file. If any entry is
missing, unsupported or prohibited, the queue is **not** silently shortened.
The original desktop player receives the selected index, all occurrence identities
and no file paths in queue metadata. Paths are resolved in-process, not forwarded
to a provider; protected local selection is disabled while casting, listening
together or remote control is active. Open the Rust library after restarting to
re-register local files; automatic restoration of the local queue is not established.
Metadata reporting otherwise remains governed by the original desktop settings.

The native Linux session gate runs `OfflineDeckPlayerSessionTest` in a separate
JVM behind a loopback-only kernel networking namespace and isolated HOME/XDG,
Xvfb and a private PulseAudio null sink. It checks the actual unmodified
Library callback, selected duplicate occurrence, pause/seek/resume/stop and
non-silent samples from that sink's monitor. No personal sound device, account
or credential is required. The fixture declines external playback reporting.
See `scripts/smoke_desktop_session.sh` and the draft desktop workflow for reproduction.

### Explicit offline timed lyrics (desktop experiment)
In **Library → Local playlists (Rust)**, open the imported local playlist, select a track, then **Attach lyrics (.lrc)**. Choose a UTF-8 line-synced LRC. Play the track and open the original Lyrics drawer. The attachment applies to that local file, including repeated occurrences, for this session only. No song title, local lyric or filename is sent by the local lyrics lookup; nothing fetches neighboring files automatically. At most 16 attachments are retained. A malformed replacement is rejected without replacing the old lyrics.

Supports minute/second stamps with optional 1–3 decimal digits, repeated stamps and one signed millisecond offset. Input and expanded lyric bytes are capped at 64 KiB and 1,024 lines. This is not a translation, romanization, word-synchronized karaoke, mobile implementation, or full parity with online lyrics. The isolated desktop playback smoke selects a generated local LRC, uses the original Lyrics state and active-line selector after seeking, and measures real PCM at the private virtual sink. It does not snapshot or visually validate the drawer.

### Optional desktop scrobble policy
With an explicitly installed JNI library selected via `KAKALIST_RUST_SCROBBLE_JNI_LIB`, the existing desktop ScrobbleManager uses Rust for two decisions: the listening-time threshold for a non-live song, and the next allowed retry instant after a transient failure. With no option (or unavailable native code), existing Kotlin remains the default. JNI receives only fixed-width numbers: duration, settings, current time, retry count/delay and a non-identity jitter number. Rust does not serialize a song or user, keep a queue, know any service URL, or send anything. Suppressing reporting, account matching, duplicates, pending handoff state and persistence remain the original Kotlin manager's responsibility. The test uses a synthetic local account, in-memory pending queue, and injected transient failure followed by successful delivery. It verifies a too-early retry cannot send, the due retry removes the item, and subsequent checks cannot double-send it; no live provider traffic is authorized by the tests.

### Optional desktop Listen Together synchronization
`KAKALIST_RUST_ROOM_SYNC_JNI_LIB` selects an already-installed local JNI library for the existing desktop room manager. Disabled or unavailable means the unchanged Kotlin policy runs. A host's last published queue, current local edits and latest room queue are reconciled using per-call numeric track aliases and occurrence indexes. The aliases never leave the process, and Rust receives no song metadata, room or user IDs, URLs or keys. Each input queue is limited to 1,000 entries; larger queues use Kotlin. Guests use the same decision point as before: small drift is ignored, moderate synchronized playback drift is corrected with bounded speed, and larger or unsynchronized jumps require a seek. Server clock estimation, stale-frame rejection, membership, transport, playback output, and local/remote permissions remain separate. This is not a Rust room server or proof of Internet jitter, account authorization, acoustic synchronization or mobile playback.

### Optional desktop FCast v3
`KAKALIST_RUST_FCAST_JNI_LIB` opts the existing desktop casting manager into Rust frame sizing, resume versus replay, send versus hold seek, and current-vs-superseded receiver status decisions. Original Kotlin/JmDNS performs discovery, owns the TCP connection and media proxy, negotiates v3, interprets metadata and applies state changes. Native code receives numbers, never the proxy media URL, request headers, credentials or receiver address. Other casting protocols and defaults are unchanged. The loopback protocol test covers replacements and replay. A separate non-skippable Linux private-network smoke exercises the original discovery/client against a synthetic receiver; no external network, real audio, account, multicast on physical interfaces or hardware receiver is involved.

## Offline application session v1
The native window uses `library::app_session::ApplicationSessionV1` as the owner of the ordered queue, playback occurrence, observed playhead and private profile lease. On startup the window never plays automatically. Enter starts a selection; R resumes the saved occurrence, including its persisted paused/playing state. The saved M3U source file may be removed after import. The selected local media must still exist inside the playlist's directory, and the normalized playlist and duration must match. Changed or corrupt state fails visibly rather than jumping to an unrelated track.

Backend contract: `start(library, playlist_id, zero_based_occurrence)` or `restore(library)` acquires a single-writer lease. Resolve `media()`, report `open(generation,duration_ms)`, execute an optional `resume_point()` and deliver actual decoder `observed(generation, position_ms)`. Seek intent/stale generations cannot overwrite confirmed playback. Notify pause acknowledgement, EOF or an explicit queue jump before reading the next occurrence; flush on shutdown. The versioned 161-byte cursor contains no track URLs or titles. It is checksum-validated (integrity, not authentication), written by private temporary-file replacement and synced on Unix. Windows ACL and real power-cut durability have not been certified. The Kotlin clients do not open this private format by default.

To repeat the 3-process pause/seek/restart and missing-media scenario on Linux, build the native window, install mpv, Xvfb and xdotool, and run `xvfb-run -a python3 scripts/smoke_session_restart.py target/release/kakalist-ui`. No account, network, personal library or physical speaker is needed.

## Original desktop app: opt-in durable offline playback

Build the trusted CLI with `cargo build --release --locked --features native-http --bin kakalist` (or the existing catalog build). Configure the already supported absolute `KAKALIST_RUST_OFFLINE_DECK_BIN` and private pre-existing `KAKALIST_RUST_CATALOG_DIR`. Start the original desktop client normally, open **Library → Local playlists (Rust)**, import an M3U, select a track, and enable **Save listening position (Rust)**. Play, pause or seek with the ordinary desktop player. Close the window/application. On the next launch click **Resume saved** in that Library. Simply opening the route does not request Rust playback. As a shortcut, pass `--local-playlists` on a fresh desktop process with both settings present; it navigates to the very same Library route after onboarding, not a second player. Leave the checkbox off and do not request Resume to keep the existing dispatch. Closing the library dialog detaches the checkpoint writer; listening in the main player can continue without further Rust checkpoints until re-enabled.

The original desktop player keeps the OS audio engine, UI controls and normal queue. For this opt-in flow one leased `bridge-app-session-v1` Rust process owns offline resume selection, playlist fingerprint, exact duplicate occurrence, validated position/paused state and private atomic storage. The app compares the snapshot hash before playing, verifies occurrence/order, passes actual player observations, and does not write a requested seek as confirmed. No path, cookie, credentials, URL or arbitrary command is accepted in the bounded session pipe. The local deck does not seed YouTube radio with local path-derived IDs. Other existing application features and normal startup services are not a blanket offline mode.

The CI exercises both the unmodified Java Sound pipeline in the Library component and the original desktop **Main** entry point. `scripts/smoke_desktop_session.sh --full-app` starts two separate real desktop JVMs, drives the Compose Library → native file picker → play third occurrence → pause/seek → quit and reopen → explicit resume flow, and independently measures non-silent PCM for each process using generated tones. Its already-onboarded profile, homes, displays, network namespaces and virtual sound sink are disposable. It does not validate onboarding, physical hardware, installer distribution, authenticated streaming or mobile playback.

## Android: private offline session (experimental opt-in build)
In an Android build that bundles and enables the Rust queue JNI, Library → New playlist offers **Copy WAVs to private library and play** and **Resume private offline session**. The first action uses the normal Android document picker: explicitly selected WAVs are copied into the app's *no-backup* folder (48 selections per queue, 32 MiB per file, 128 MiB private-media cap). The importer keeps neither access tokens, original labels nor URI grants; reopening does not require the original content provider. Identical audio is de-duplicated on disk, never in the ordered queue. Clear application storage to remove the private copies; a fine-grained management UI is not implemented. Default builds have neither menu action, and existing media and permission grants are not migrated.

An in-process, capped, non-pointer JNI handle owns the same Rust session as the Linux player. Media3 owns audio focus, notifications, decoder and system controls. Only previously imported private filenames are eligible; a missing required file or unavailable JNI is reported without remote fallback. The native queue is excluded from the regular account-oriented persistence path. Resume explicitly opens/validates the stored occurrence against the loaded duration, then seeks to the previous playhead. A saved paused track stays paused.

The fork's connected check first tests normal ContentResolver/queue/playback behavior; then two separate instrumentations, with an explicit Android process force-stop and airplane mode, exercise the actual installed MusicService/MediaController. They use a generated FileProvider content URI for identical WAV occurrences, delete the source, and check a paused seek, fresh service launch and resumed audio-clock progress. JVM verification does not replace that Android runtime check; do not infer physical audio, OEM background or Bluetooth parity.

### Start without developer settings (unsigned portable test build)
Extract the **whole** ZIP to a local folder you own. On Windows open **Open Kakalist.cmd**; on macOS run **Open Kakalist.command** from Terminal; on Linux run **sh ./open-kakalist.sh** in a terminal. If your OS blocks an unsigned executable, stop rather than bypassing the warning. From a source build the equivalent is **kakalist start**. This is a keyboard-driven text interface, not a replacement for the original graphical application. No account, environment variables, system installation or legacy database are required. A private OS-default profile is created; importing does not copy music. Native Linux X11 users can also use the separate **kakalist-ui** executable, with I to import, E to export, and Enter to play. Windows/macOS graphical builds and accessibility certification have not been established.

Press **I** and enter the path to your M3U, CSV or TSV. For a third-party spreadsheet, inspect the sample and enter four column numbers in **path title artist album** order (1-based, 0 skips an optional column). Confirm the header and import. **B** selects a saved list and displays tracks; **P** plays from the selected number to the end using ffprobe and ffplay on PATH (separate optional installation; the app never downloads them). **E** saves a new spreadsheet-safe CSV beside the source, even if the source playlist was later removed; the local audio must remain available. **Q** closes the text interface. It supports normal terminal keyboard input; audio is foreground sequential playback, not the X11 graphical pause/seek player.

The CSV is deliberately a four-field playlist, not a byte-preserving backup of the originating document, its formatting, durations, comments, other columns, or duplicate-specific account metadata. Each data cell starts with the literal ASCII string **text:** so formulas, including values beginning with whitespace, are never written as spreadsheet formulas. A versioned header tells Kakalist to remove **exactly one** such prefix on explicit mapped reimport. Thus a title already beginning with “text:” remains unchanged. Plain third-party CSV is never automatically unescaped. Kakalist guards its own output; do not strip prefixes before opening untrusted spreadsheets. Row and byte caps, media scope and no-overwrite checks apply to both directions. Filesystems without exclusive hard-link publication fail instead of publishing a partly written file.
