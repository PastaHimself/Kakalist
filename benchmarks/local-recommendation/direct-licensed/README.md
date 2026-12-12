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

### Independently staged catalogs: manual byte verification only

The same executable also accepts a separately reviewed manifest. This mode does **not** run the composer, decoder or player. It doesn't assume a catalog item is unheard, know anyone's taste or consult a provider. It verifies the exact files in a static private directory and counts distinct identities. Selection quality, true coverage, and app playback remain unmeasured. The older one-directory command above remains a fixed fictional composer/decoder regression for the three original OGA assets.

1. A curator checks the original release/recording, exact publisher file for each variant, all credited artists, the terms applying to the recording **and** intended use (including samples/other rights when relevant). Do not import uncertain records. Keep source links and any attribution, license notices and modification statements required for the intended use. No redistributed audio or derived ranking data.
2. Freeze the full manifest and obtain its approved SHA-256 from that trusted review, independently of the staged copy. A checksum copied from an unreviewed file is not permission. The 90-day review freshness window is a conservative project policy, not a Creative Commons license expiration or a revocation check. The verifier cannot detect fabricated metadata, all distinct recordings masquerading under aliases, incorrect curator assertions or a revocation unknown to it.
3. Supply a private nonchanging local directory containing only the expected, manually staged files. No downloads or external services. Do not use an untrusted concurrently writable stage. Example invocation from repository root:

```sh
cargo run --locked --offline --manifest-path rust/player/Cargo.toml --example licensed_local_audio -- \
  --reviewed-manifest /path/to/reviewed.tsv "$APPROVED_MANIFEST_SHA256" /path/to/private-stage
```

**Schema v1.** Use the exact two header lines in [recordings.tsv](recordings.tsv), replacing the first line's second field with the **actual** UTC Unix seconds of the catalog permission review. UTF-8 TSV, one row per asset variant; no empty fields. Review/time/header/body are all pinned by the external digest. Same recording across encodings = same namespaced recording/artist/release IDs, identity metadata and positive release track ordinal, but distinct asset variant ID, source-file URL, safe local basename, byte length, SHA-256. Multiple recordings may share one release/source page. Exact artist IDs have the form `namespace:artist:key`, alongside `namespace:recording:key` and `namespace:release:key`; namespace/key use lowercase ASCII slug characters. Use `|` to list all ordered credited artist IDs, names and corresponding HTTPS provenance links; all three lists must align. Nonperformer attribution (e.g. a Hochschule) goes in `additional_attribution_parties`, pipe-separated, or `-` if none required. Put the complete applicable credit/notice in `attribution_notice`; it must include every artist and every additional credited party verbatim. These extra parties do not count as recording artists. Responsibility for identifying all required parties remains with the curator. The original catalog uses single-recording releases as fixture-local IDs, not external registry IDs. Format IDs are local curator keys, not YouTube or MusicBrainz mappings. Do not create extra recording/artist IDs merely because a title, encoding URL or genre differs.

Supported declarations are CC0-1.0, CC-BY-3.0 and CC-BY-4.0 with their exact canonical Creative Commons HTTPS URLs; no blanket domain/label permissions. Curator-supplied URLs are inert attribution/provenance fields, never fetched. Checks reject unknown schema/license, future or stale review, duplicate URLs/hashes/variant IDs or file basenames, conflicting artist credits, ambiguous release slots, unsupported identifiers, symlinks in place of media files and missing/swapped/wrong-size bytes. Limits: 256 KiB UTF-8 manifest, 256 assets, 64 MiB per asset, 256 MiB total, eight credited artists per asset. Any invalid row or file fails the entire snapshot. Nothing is persisted or exported.

**Second publisher, reproducible independent staging.** [ORCA.nrw OER-Tracks](https://www.orca.nrw/oer/oer-erstellen/oer-tracks/) explicitly credits the individual creator **and Fachhochschule Dortmund** for each of these [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) tracks: *Fragile* (Lucien Kemper), *Flowers* (Cedric Galke), and *Far Away* (Luise Frentzel). [The exact manifest](orca-oer-tracks.tsv) includes full attribution and pins each unmodified publisher MP3, not the artwork, a mirror, a stem, or another encoding. These are three distinct works, not three encodings of one work. The single release key and ordinals 1–3 identify this particular curated selection, not an external album or publisher track-number assertion. The artist provenance field links to the publisher's shared credit page, not a claim that these creators have personal ORCA profiles. These declarations do not independently clear unidentified third-party samples.

The reviewed manifest SHA-256 on 2026-12-11 was `ed1260198ee0bf9f313396843b0bad8a0160b15d03b16294476d48dc19c933f7`. Using that exact pin and manifest in the command above verified 25,714,520 staged bytes: 3 assets, 3 recordings, 3 named artists, 1 selection. Removing one file made the command exit nonzero. A separate host check decoded all three original MP3s to a null sink. No files were bundled or streamed by the app. This measures catalog-file identity, not personalized relevance or available-at-time recommendation coverage.
