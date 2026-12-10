# Private, in-memory recommendation MVP (experimental Rust API)

`recommend::rank(catalog, seed_ids, excluded_ids, limit)` uses only the supplied rows and explicit seed track IDs. It returns an ordered list of opaque IDs and reports Personal or ColdStart. No filesystem, external account, model download, telemetry, clock, or new dependency. There is no app UI or automatic recommendation collection in this MVP.

* Give it a catalog the caller is allowed to expose; pass hidden/disliked/already-played IDs in exclusions. Exclusions also suppress seed influence. Never use a recommended ID as authorization to stream. Unknown/unavailable seeds are ignored. Duplicate catalog IDs, limits above 32, more than 32 seeds or over 10,000 catalog/exclusion rows fail explicitly.
* Use stable **local** IDs, stable artist IDs (zero = unknown), and a fixed 64-bit tag vocabulary shared across this candidate catalog. Integers must not contain account identifiers. Seed affinity uses maximum tag overlap (Jaccard) and a same-artist bonus, with a small popularity prior. A greedy reranker penalizes repeated artists and tag overlap. Ties use popularity, release ordering, then ascending ID; independent of input order.
* No history is persisted. Without usable seed metadata the result is a diversified cold-start shelf, not personalized inference. Missing/mislabeled metadata degrades results. Streaming authorization, content filtering and presentation remain caller responsibilities.

## Reproduce the evaluation
```sh
cd rust/player
cargo test --locked --lib recommend::
cargo run --release --locked --example evaluate_recommend
```
Four fixed synthetic catalogs of 2,048 rows, eight synthetic taste profiles each. Up to four explicit likes come from the earlier 512 rows; all recommendations are held out in the later 1,536. Graded relevance uses hidden genre and substyle, not the visible ranking score. About one seventh of rows get a misleading genre; about one eleventh have no tags. No fitting, real users, credentials or provider requests. Tags were deliberately designed to predict these synthetic preferences: this is an algorithmic sanity check, **not a real listener study or evidence of better retention**.

Measured once on the Linux VPS with Rust 1.89, release build; latency varies across hardware. Median/p95 rank-only time over 32 calls; baseline sort uses the already filtered candidate slice (no access check or UI). nDCG@10 weights highly relevant items near the top; precision counts any relevant genre match; unique artists is one diversity proxy.

| Method | nDCG@10 | Precision@10 | Unique artists @10 | Median / p95 |
|---|---:|---:|---:|---:|
| Seed-aware ranker | .709 | .722 | 10.00 | 458 / 499 µs |
| Popularity | .032 | .125 | 3.00 | 6 / 19 µs |
| Most recent | .039 | .125 | 3.00 | 3 / 4 µs |
| Popularity, one per artist | .046 | .125 | 10.00 | 13 / 16 µs |
| Same model, no seeds | .043 | .125 | 10.00 | 344 / 380 µs |

The matched-diversity control shows the simulated relevance win is not just because the ranker includes more artists. The raw recency/popularity scores run much faster. These catalogs intentionally group releases by artist, so the raw artist-diversity gap should not be generalized. Next product gate: explicitly opt into a shelf, show why a result was suggested, bound candidate construction, evaluate against a licensable independent dataset or consented blinded listening judgments, and measure device frame impact. No claim of Android responsiveness, human taste, or lossless coverage of conflicting tastes.

**Stronger control and taste-shift result (same fixture, independent run).** Ranking purely by the best seed Jaccard/artist overlap, then popularity/recency, scored **.725 nDCG, .741 precision, 8.88 unique artists and 122 µs p95**; the proposed reranker scored .709/.722/10.00/514 µs. It trades some relevance and time for additional artists, not a better recommendation engine overall. Under a predeclared stress transformation (target genre shifts by four of eight; old seeds unchanged), both personalized models fell to **0.000** nDCG and precision. Cold start stayed at .043 nDCG/.125 precision and simple popularity at .032/.125. Neither model detects changed tastes. **Keep the reranker experimental and off by default.** Do not sell diversification as a relevance improvement. A product trial should compare simple seed matching first, allow resetting seeds or using cold start, and test latency on the actual device.
