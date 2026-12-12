# Saved together: explicit, local candidate retrieval

**Scope:** only the existing private offline Library in Android builds that
explicitly enable `-PkakalistRustQueueJni=true` with the matching bundled JNI.
No changes to default/release flags, Home, the online queue, provider access,
or the experimental adaptive scorer. No tags, histories or new dependencies.
This is not a Daily Mix, a new-music claim or evidence of improved taste prediction.

## Try it

1. Use WAV files you have rights to use. In Library → New playlist, choose
   **Copy WAVs to private library and play**. Import A and B. Repeat for A, C
   and D. The existing action copies files into private app storage and plays
   the set; each file must fit 32 MiB and the store must fit 128 MiB.
2. **Browse saved offline sets** → the two-track set → **Related** next to A.
   Only this action looks for related sets. Expect C and D from the other
   set, not A/B. The offline importer retains no original titles; tracks are
   identified by set and position. A track without overlapping sets gives
   an empty explanation, not filler.
3. Nothing plays merely by browsing. Tap a result to open that exact
   occurrence in its original saved order. This replaces the active queue
   using existing private playback. Dismiss instead to keep current playback.

## Boundaries and failure cases

- The private importer names copies by SHA-256 at import. Equality means
  identical private reference, not a title, inferred artist, acoustic or
  cross-service recording match. No rehashing or PCM decoding for ranking.
- A serial IO dispatcher runs an interruptible Rust query. No startup hook,
  global result cache, history writes or telemetry. Check interrupt status
  at entry, during directory enumeration, between sets and before return.
  An individual in-flight filesystem call need not stop immediately.
- Inspect at most 1,024 directory entries (fail above this limit), then up to
  64 sibling snapshot IDs in lexical order. The UI discloses truncation;
  these are not the most recent 64. Read only private, compact (≤8 KiB)
  snapshots of 1–48 local references. Check the existing private-path,
  file-size and RIFF/WAVE readiness rules once per distinct file per query
  for source and qualifying sets. Missing or unsafe rows invalidate that
  set. This is **not** a codec or complete byte-integrity test.
- Count distinct unordered sets containing each exact seed/target pair.
  Repetitions and reordered copies don't inflate support. Exclude every
  source-set track, return each other reference once. Order by support
  descending then representative set ID and occurrence ascending, cap six.
  The earliest eligible ID represents duplicate memberships.
- The worker returns set IDs, indices, counts and ephemeral ordered-membership
  digests. Recheck both snapshots and readiness before handing the selection
  to the existing saved playback path, which validates files again. This
  is not an atomic lock spanning the two calls; the Android importer creates
  new random manifest names rather than editing snapshots in place.
- Genuinely different music without any shared file is out of scope.
  There is no evidence about how often real libraries overlap.

## Verification

Run the existing desktop tests on a Unix JVM with
`KAKALIST_TEST_PLAYLIST_JNI` set to the absolute path of the host library
from `cargo build --locked --manifest-path rust/player/Cargo.toml -p kakalist-playlist-jni`.
For the pinned public-file test also set `KAKALIST_TEST_CC0_WAV_DIR` to a
directory containing these original files (no automatic downloads or
redistribution). The test checks SHA-256 before use. Tests skip without
their respective environment variables.

| Creator | CC0 publication | Exact filename(s) |
| --- | --- | --- |
| Umplix | [Battle! (Rocky Cliffs)](https://opengameart.org/content/battle-rocky-cliffs) | battle_rocky_cliffs.wav |
| qubodup | [Two Simple Game Music Loops](https://opengameart.org/content/two-simple-game-music-loops) | levelmusicloop-tigrun.wav, menumusicloop-tiggo.wav |
| TAD | [Once Upon a Time](https://opengameart.org/content/once-upon-a-time-loop) | once_upon_a_time_loop.wav |
| Nostromo | [Space Ranger](https://opengameart.org/content/music-loop-strong-downtempo-seamless) | space_ranger_seamless_loop.wav |

Run `./gradlew :shared:desktopTest --tests '*RustRelatedSetTest*' --tests '*RustOfflineSessionJourneyTest*'`
or execute the two JUnit 4 classes directly with the matching Kotlin runtime.
The latter passed all five tests against host JNI, including interrupted
queries, duplicate sets, stale position, missing sibling, cap/order, seed
aliases, no overlap, and unchanged cursor in an active session. All five
publisher WAVs were separately decoded with `ffmpeg -v error -xerror -i INPUT -f null -`.
On deliberately constructed sets AB, ACD, EAC, all three returned targets
resolved to the expected bytes by name and saved position, with C first.
Those are controlled memberships, **not** listener judgments. No Android
device playback, timing, power or scrolling result follows from this test.

## Why audio ranking was rejected

A separate engineering screen used disjoint first-half queries and
second-half candidates, one correct recording among five. No user histories,
model fitting, provider IDs or sealed listening holdout. The rejected
six-band filter normalized magnitudes within 12 spaced 2,048-frame windows.
Controls were fixed order, RMS level and normalized first-difference RMS.
The first panel used the five originals above. A sixth [OwlishMedia WAV](https://opengameart.org/content/happy-clappy-loop)
was float, deliberately unsupported. The declared second panel used fresh
PCM16 recordings and repeated the same queries with alternating gain
0.25/0.5 on first halves only.

| Mean reciprocal rank | Order | RMS | Normalized difference | Six bands |
| --- | ---: | ---: | ---: | ---: |
| Initial five | .457 | .900 | .750 | .767 |
| Fresh five | .457 | .700 | .900 | .900 |
| Fresh, attenuated | .457 | .457 | .900 | .900 |

Fresh CC0 sources: [mrpoly](https://opengameart.org/content/menu-music),
[wipics](https://opengameart.org/content/menu-music-1),
[Emma_MA jazz](https://opengameart.org/content/jazz-n-brass-loop),
[Emma_MA winter](https://opengameart.org/content/wintery-loop),
[emanresU](https://opengameart.org/content/8-bit-curious-theme).
The six-variation archive was entirely float WAV; three of eight fallback
files were PCM24 or float and ineligible by format. On the fresh panel,
six-band retrieval tied the normalized baseline, missing its declared
>0.05 MRR improvement under attenuation with no regression on raw audio.
No retuning or UI for either audio score. This tiny same-recording check
cannot establish cross-track similarity or listener preference.
