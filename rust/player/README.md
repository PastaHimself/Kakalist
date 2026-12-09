# Kakalist native player: offline playlists

This is the first Rust migration slice, not a replacement for the Android, iOS or desktop app. The existing builds, library and accounts are untouched. The native command reads your M3U/M3U8, displays the tracks, and plays locally available audio in order. You do not need to sign in.

## Try it

From this directory, use Rust 1.85 or later. Only playback needs FFmpeg's `ffprobe` and `ffplay` on PATH and a working audio device. The crate has no third-party Rust dependencies.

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

## Format compatibility

The import follows [UniversalPlaylistParser](../../shared/src/commonMain/kotlin/com/metrolist/shared/playlistimport/UniversalPlaylistParser.kt); the normalized export follows [CollectionExportFormat](../../shared/src/commonMain/kotlin/com/metrolist/shared/utils/CollectionExportFormat.kt). The Rust reader accepts UTF-8 and BOM-tagged UTF-16 (plus the Kotlin first-ASCII-character heuristic for BOM-less UTF-16), rejects malformed encodings, and honors the Kotlin size and track-count limits. Order, repeated references, display titles, artists, and fractional EXTINF durations survive export and reimport. Two fork-compatible comments carry important intent: `#METROLIST:TITLE-ONLY` prevents accidental splitting of track titles, and `#METROLIST:ARTIST-LENGTH:n` counts UTF-16 code units, not UTF-8 bytes. A supplementary-plane character therefore counts twice. The fixture exercises both annotations. Normalization is not a byte-for-byte backup: comments and directives outside this documented track metadata are not exported. Do not use it to normalize HLS manifests.

The player supports common single-file local audio containers. It intentionally does not resolve provider IDs, remote streams, Android content URIs or nested/network playlists. Such references are preserved in exports. Paths, not URLs, preserve literal `+` characters. A `file://` URI percent-decodes UTF-8 once.

## Tests

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked -- --ignored  # includes real ffprobe/ffplay with SDL dummy audio
```

The integration test generates two PCM WAV files. It checks continued playback across corrupt, missing and remote entries and seeks to a position in the queue. Dummy output exercises the decoder and the backend exit contract, not physical speakers. Device, lockscreen, background playback and platform-specific integration are unverified.

## Migration boundaries

| Area | This PR | Before replacing the Kotlin path |
| --- | --- | --- |
| Playlist import/export | Offline M3U track order, label disambiguation, encoding, references, normalized UTF-8 export | Differential corpus from both clients; CSV/JSON/plain text and provider imports; platform URI resolution |
| Playback | Rust owns queue order, start position, per-track errors and continuation; FFplay handles audio on the desktop host | Interactive transport, seek within a track, audio focus and interruption, real-device platform media sessions |
| Library | No production DB reads or writes | Versioned persistence and lossless migration/rollback against Room fixtures; an accessible library UI |
| Online/account features | No network and no credentials | Signed-in/anonymous playback, sync, downloads, lyrics and settings with parity evidence |
| Distribution | Optional native developer CLI; unchanged existing Gradle and Xcode targets | Desktop audio/packaging and Android/iOS adapters, end-to-end builds and playback on supported devices |

A desktop frontend can call `Playlist::read` and `play_queue`; the parser does not depend on FFmpeg or the UI. Replace the `AudioOutput` adapter for other hosts rather than invoking FFplay on a phone. For Android/iOS, add a versioned FFI surface to exchange owned track metadata and dispatch playback to the platform media session. Do not wire an experimental adapter into the existing app until import fixtures, persistence recovery and playback lifecycle tests pass on that target.
