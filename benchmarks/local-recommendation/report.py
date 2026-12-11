"""Rebuild report from aggregate results only. No participants, event dumps or credentials."""
import json
from pathlib import Path
here=Path(__file__).parent
def read(n):return json.loads((here/n).read_text())
d=read('familiar-validation.json');v=read('surface-validation.json');b=read('validation-r2.json')
best=d['best'];su=d['surfaces']; a=su['home']['all']
print("""# Recommendation evidence and decision

**No-go for default deployment.** Neither Rust challenger beat the best validation comparator on Home; both missed the prescribed +0.01 absolute improvement. The separate chronological final test was left unopened when validation failed. This is measured real-listen validation, **not a final test-set result, listener study, or proof of Spotify-like personalization**. The production integration remains a distinct correctness, consent, and phone-performance question.

## Native candidate vs controls

Four training UTC days / one validation UTC day, 22,388 training listens and 2,176 validation listens. Of 1,024 selected chronological validation predictions (862 listeners), 104 Home targets (78 distinct listeners) and 42 Discovery targets (36 listeners) were actually eligible. No evaluated pool was empty. These figures measure the benchmark retrieval path, not the live provider's music coverage. The complete validation JSONs contain per-cohort values, paired bootstrap intervals, conditional-on-candidate scores and MRR@20.

| Mode | Reachable (listener macro) | Adaptive | Familiar slots | Best comparator | Difference [95% paired interval] |
|---|---:|---:|---:|---|---|""")
for s in ('home','mix','discovery','autoplay','home_common_no_seeds'):
  x=su[s]['all'];sel=best[s];old=v['surfaces'][s]['all']['scores']['adaptive']['ndcg10'];delta,lo,hi=x['paired_ndcg10_vs'][sel]
  print(f"| {s} | {100*x['reachable_macro']:.2f}% | {old:.5f} | {x['scores']['adaptive']['ndcg10']:.5f} | {sel} {x['scores'][sel]['ndcg10']:.5f} | {delta:+.5f} [{lo:+.5f}, {hi:+.5f}] |")
print("""
Scores above: macro-listener nDCG@10. Seed-excluded shared Home is a sensitivity test, not the primary objective. Native Home and Mix currently implement the same ranker. Identical offline results are not two independent successes. Source commit 6a7f6fa5fe8b53099ac3aa92b1d56c11ca9cfc54; production policy is not inferred from the benchmark.

### Home, common 256-candidate pool and 20-output cap

| Method | nDCG@10 | Recall@10 | Recall@20 | MRR@20 | Distinct artists / 10 | Novelty (bits) | Catalog coverage@10 |
|---|---:|---:|---:|---:|---:|---:|---:|""")
for n,m in a['scores'].items():
 vals=[m[k] for k in ('ndcg10','recall10','recall20','mrr20','artist_diversity10','novelty10','catalog_coverage10')]
 print('| '+('familiar Rust candidate' if n=='adaptive' else n)+' | '+' | '.join(f'{x:.4f}' for x in vals)+' |')
print("""
Pinning details: unmodified baseline local::compute from fork main 71f8d9b; runner resolves up to 32 earlier positive-proxy seeds, including their off-pool metadata. No actual user likes were in these data. Seed exclusion penalizes predicting a repeated seed under natural Home; the common no-seeds row addresses that ambiguity. Implicit ALS, ItemKNN, SessionKNN and 32/64-d SGNS are actual independent implementations trained only on early data. The collaborative models are **benchmark oracles** in this catalog-ID domain, not weights that can be installed and used on YouTube. Personal replay and artist-frequency are strong lightweight, deployable-style controls. The 1,024-row control benchmark in validation-r2.json includes full-list MRR separately; never compare its scores directly with the 256-row engine test.

### Home robustness
| Cohort | Queries | Listeners | Reachable (macro) | Challenger minus best overall validation control [95% interval] |
|---|---:|---:|---:|---|""")
for g in ('cold','sparse','warm','observed_shift_proxy','item_new','artist_new'):
 x=su['home'][g];delta,lo,hi=x['paired_ndcg10_vs'][best['home']]
 print(f"| {g} | {x['queries']} | {x['listeners']} | {100*x['reachable_macro']:.2f}% | {delta:+.5f} [{lo:+.5f}, {hi:+.5f}] |")
print("""
The shift proxy had 25 listeners and zero reachable targets: a zero difference means **no information**, not successful adaptation. Cold contexts had no earlier observed listens, so the baseline fallback cannot show that a cold-start experience feels useful. Listener clustering reduces repeat-query dependence but does not correct unrepresentative windows or comparator selection optimism. Blinded subjective preferences have not been collected; no private data/telemetry.

## What to do next, not what to claim

1. Measure the live eligible pool separately from reranking using a consented, local-only evaluation or a suitably licensed anonymous corpus with item-ID and retrieval ground truth. Report where candidates come from, coverage and why targets are missed. Do not equate name matching or a video URL with playback entitlement.
2. Do not spend the untouched last-day test on another post-hoc weight tweak. First obtain a materially different, hypothesis-driven retrieval proposal and a new development split; lock the final evaluation and runnable exact build beforehand.
3. No new default model, existing player changes, inference weights, or performance claims follow from these scores. Any opt-in experiment remains reversible and must satisfy separate privacy resets, profile isolation, Android latency/startup/frame and real-listener gates.
""")
