# A playable local source without a YouTube Music crosswalk

This is a three-recording **host engineering proof**, not a new app feature or a quality evaluation. The [pinned metadata](recordings.tsv) names the creator, links to the source recording and creator profile, lists a direct media URL, and pins size and SHA-256. It contains no audio. The creator-authored source pages offer [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/); “We Don’t Stop” also lists GPL 2.0, and this trial uses its CC0 option. Page declarations are evidence, not proof of rights in samples; no other recordings, artwork, site listings, or changing files are cleared by this experiment. Keep credit and the individual source links when showing this shortlist.

### What the test actually does

1. An engineer puts the **three specific files** in a private folder with the manifest’s safe local filenames. Nothing in the regression requests a URL or reads the user’s music library. HTTP 200 is not sufficient: the local file must match its exact pinned digest. A missing, changed, or ambiguous file is not selected. No track is mapped by spelling or guessed provider ID.
2. Entries are admitted to the existing Rust soft-quota Discovery composer as an explicitly licensed local lane. Creator-profile URLs and source-page IDs distinguish the three entries; numeric keys apply only to that snapshot. Consent and “locally unheard” are explicit **fictional fixture assumptions**. The recent and taste lanes are empty. No model is downloaded and no recommendation is automatically played.
3. For an explicit selection by exact source-page ID, the regression constructs a one-item in-memory playlist and uses the existing `LocalMedia` and `play_queue` APIs. The test output rechecks the digest and, in the optional real-file run, decodes the selected audio stream completely with a file-only FFmpeg process to a null sink. That tests bytes and decoding, **not** audio output, the Android application, account availability, listener preference, future URL availability or Spotify/YouTube interoperability. Use an isolated, unmodified staging folder; this is not a loader for untrusted/changing catalogs or a guarantee against filesystem races. Do not copy its per-file hashing into app startup.

### Reproduce

From the repository root with its locked Rust toolchain/dependencies available:

```sh
cargo test --locked --offline --manifest-path rust/player/Cargo.toml --test licensed_local_audio
```

The two default tests use generated PCM fixtures and an empty catalog directory. The real-media check is a separate example, not a Cargo test. It needs all three real files and a host FFmpeg executable. To run it, manually obtain only the linked creator-posted files, confirm rights and hashes, assign the manifest’s local filenames in a private folder, then:

```sh
cargo run --locked --offline --manifest-path rust/player/Cargo.toml \
  --example licensed_local_audio -- /absolute/path/to/isolated-folder
```

Without the directory argument, with missing or changed files, or with a decode failure, the example exits unsuccessfully. Running Cargo’s ignored tests never invokes it.

Never substitute a remaster, streaming page, equivalent title, or changed hash. One static catalog of three artists shows that direct local audio is technically possible without scraping or matching YouTube identifiers. It says nothing about whether a production-scale licensed catalog can cover listeners’ next unheard choices. Leave Discovery disabled and the chronological final split sealed.
