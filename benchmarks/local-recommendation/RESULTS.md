# Recommendation evidence and decision

**No-go for default deployment.** Neither Rust challenger beat the best validation comparator on Home; both missed the prescribed +0.01 absolute improvement. The separate chronological final test was left unopened when validation failed. This is measured real-listen validation, **not a final test-set result, listener study, or proof of Spotify-like personalization**. The production integration remains a distinct correctness, consent, and phone-performance question.

## Native candidate vs controls

Four training UTC days / one validation UTC day, 22,388 training listens and 2,176 validation listens. Of 1,024 selected chronological validation predictions (862 listeners), 104 Home targets (78 distinct listeners) and 42 Discovery targets (36 listeners) were actually eligible. No evaluated pool was empty. These figures measure the benchmark retrieval path, not the live provider's music coverage. The complete validation JSONs contain per-cohort values, paired bootstrap intervals, conditional-on-candidate scores and MRR@20.

| Mode | Reachable (listener macro) | Adaptive | Familiar slots | Best comparator | Difference [95% paired interval] |
|---|---:|---:|---:|---|---|
| home | 8.67% | 0.03332 | 0.03375 | ials 0.03453 | -0.00078 [-0.00902, +0.00751] |
| mix | 8.67% | 0.03332 | 0.03375 | ials 0.03453 | -0.00078 [-0.00902, +0.00751] |
| discovery | 3.64% | 0.01127 | 0.01127 | existing_local 0.01153 | -0.00027 [-0.00252, +0.00213] |
| autoplay | 6.48% | 0.02633 | 0.02633 | artist_frequency 0.02633 | +0.00000 [+0.00000, +0.00000] |
| home_common_no_seeds | 3.64% | 0.01127 | 0.01127 | existing_local 0.01153 | -0.00027 [-0.00252, +0.00213] |

Scores above: macro-listener nDCG@10. Seed-excluded shared Home is a sensitivity test, not the primary objective. Native Home and Mix currently implement the same ranker. Identical offline results are not two independent successes. Source commit 6a7f6fa5fe8b53099ac3aa92b1d56c11ca9cfc54; production policy is not inferred from the benchmark.

### Home, common 256-candidate pool and 20-output cap

| Method | nDCG@10 | Recall@10 | Recall@20 | MRR@20 | Distinct artists / 10 | Novelty (bits) | Catalog coverage@10 |
|---|---:|---:|---:|---:|---:|---:|---:|
| familiar Rust candidate | 0.0338 | 0.0508 | 0.0583 | 0.0292 | 0.2993 | 5.9402 | 0.4375 |
| artist_frequency | 0.0329 | 0.0531 | 0.0733 | 0.0281 | 0.2951 | 5.9378 | 0.4287 |
| existing_local | 0.0115 | 0.0247 | 0.0281 | 0.0078 | 0.2918 | 5.8506 | 0.3301 |
| i2v32 | 0.0187 | 0.0289 | 0.0402 | 0.0163 | 0.3536 | 5.9089 | 0.1484 |
| i2v32_q8 | 0.0187 | 0.0289 | 0.0402 | 0.0163 | 0.3528 | 5.9078 | 0.1484 |
| i2v64 | 0.0203 | 0.0315 | 0.0353 | 0.0171 | 0.3573 | 5.9680 | 0.1777 |
| i2v64_q8 | 0.0203 | 0.0315 | 0.0353 | 0.0171 | 0.3573 | 5.9681 | 0.1777 |
| ials | 0.0345 | 0.0509 | 0.0692 | 0.0307 | 0.3646 | 6.0452 | 0.3467 |
| itemknn | 0.0237 | 0.0455 | 0.0669 | 0.0186 | 0.3010 | 5.6308 | 0.2363 |
| personal_replay | 0.0333 | 0.0539 | 0.0772 | 0.0286 | 0.3058 | 5.6276 | 0.2754 |
| pop | 0.0232 | 0.0422 | 0.0603 | 0.0187 | 0.3000 | 5.4510 | 0.0098 |
| sessionknn | 0.0265 | 0.0489 | 0.0654 | 0.0207 | 0.2999 | 5.4860 | 0.0791 |

Pinning details: unmodified baseline local::compute from fork main 71f8d9b; runner resolves up to 32 earlier positive-proxy seeds, including their off-pool metadata. No actual user likes were in these data. Seed exclusion penalizes predicting a repeated seed under natural Home; the common no-seeds row addresses that ambiguity. Implicit ALS, ItemKNN, SessionKNN and 32/64-d SGNS are actual independent implementations trained only on early data. The collaborative models are **benchmark oracles** in this catalog-ID domain, not weights that can be installed and used on YouTube. Personal replay and artist-frequency are strong lightweight, deployable-style controls. The 1,024-row control benchmark in validation-r2.json includes full-list MRR separately; never compare its scores directly with the 256-row engine test.

### Home robustness
| Cohort | Queries | Listeners | Reachable (macro) | Challenger minus best overall validation control [95% interval] |
|---|---:|---:|---:|---|
| cold | 311 | 311 | 1.61% | +0.00000 [+0.00000, +0.00000] |
| sparse | 261 | 241 | 4.36% | +0.00062 [-0.01191, +0.01336] |
| warm | 452 | 367 | 16.89% | -0.00215 [-0.01959, +0.01431] |
| observed_shift_proxy | 26 | 25 | 0.00% | +0.00000 [+0.00000, +0.00000] |
| item_new | 935 | 804 | 4.26% | +0.00779 [+0.00389, +0.01245] |
| artist_new | 775 | 698 | 1.07% | +0.00000 [+0.00000, +0.00000] |

The shift proxy had 25 listeners and zero reachable targets: a zero difference means **no information**, not successful adaptation. Cold contexts had no earlier observed listens, so the baseline fallback cannot show that a cold-start experience feels useful. Listener clustering reduces repeat-query dependence but does not correct unrepresentative windows or comparator selection optimism. Blinded subjective preferences have not been collected; no private data/telemetry.

## What to do next, not what to claim

1. Measure the live eligible pool separately from reranking using a consented, local-only evaluation or a suitably licensed anonymous corpus with item-ID and retrieval ground truth. Report where candidates come from, coverage and why targets are missed. Do not equate name matching or a video URL with playback entitlement.
2. Do not spend the untouched last-day test on another post-hoc weight tweak. First obtain a materially different, hypothesis-driven retrieval proposal and a new development split; lock the final evaluation and runnable exact build beforehand.
3. No new default model, existing player changes, inference weights, or performance claims follow from these scores. Any opt-in experiment remains reversible and must satisfy separate privacy resets, profile isolation, Android latency/startup/frame and real-listener gates.
