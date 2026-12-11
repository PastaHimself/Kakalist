# Does expanding the pool put familiar songs into the top ten?

Yes **with a replay-oriented ranking**, not with the existing seed-excluding local algorithm. On 1,024 development queries from 862 listeners:

| Ranking | Fixed 256-track pool | Next-listen top-10 hits | Listener-macro nDCG@10 | Fraction of the top ten previously heard |
|---|---|---:|---:|---:|
| Original native local seed scorer | A (previous) | 27 | .01153 | .01% |
| Original native local seed scorer | B (include earlier local plays) | 27 | .01153 | .01% |
| Simple recent play count, then latest timestamp | A | 66 | .03333 | 8.00% |
| Identical simple replay ranking | B | 92 | .04871 | 34.10% |

**Paired comparison holding replay ranking fixed:** macro nDCG@10 gained .01538, 95% user-cluster interval [.00843, .02351]; macro Recall@10 gained .02301 [.01392, .03364]. All 26 additional top-ten hits were repeat tracks. Of 89 repeated next tracks, 58 were hit by A/replay and 84 by B/replay. Both hit only 8 of 935 newly observed next tracks, compared to 27 for the unchanged native seed algorithm. None of the four approaches scored a first-time artist in the top ten in this particular proxy cohort. Therefore don't replace discovery with replay. A clearly labeled opt-in familiar shelf can be tested without inventing a global mapping or recommending unavailable past tracks. These are development results on an observational sample; neither satisfaction, new-artist discovery, a safe provider catalog, nor deployment performance follows.

All four arms get the same chronological history without future records and the same pool cap. The native scorer was invoked directly and every top ten matched an independent metadata-only reconstruction. Its refusal to suggest seed tracks is a chosen product behavior, not a bug. Comparing its raw overall next-listen score with a repeat predictor mixes different objectives. The end-to-end fixed-ranker, different-pool comparison isolates the relevant effect.

Reproduce with the PR #6 native example and previously pinned development data: `OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 python3 rank_sanity.py --base /absolute/path/to/benchmarks/local-recommendation --runner /absolute/path/to/rank_local_batch > rank-validation.json`. This is a separate 40 MiB bounded re-read; no bulk dataset or final holdout is downloaded. See RANK-SANITY-PROTOCOL.md for a priori metrics. Full aggregate cohort stats, macro MRR@10, intervals and CRC-independent SHA256 manifests are included; no individual events/models.
