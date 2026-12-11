# Experimental Discovery candidate assembly

**Not activated in Kakalist.** This is an original, bounded Rust stage between local source construction and presentation. It accepts pre-ranked lists; it does not fetch neighbors, call InnerTube, monitor listening, rerank Home, start playback, or send an ID to a provider. Nothing invokes it from the shipped app. Its value for actual listeners is not established.

## Snapshot contract

A producer with separate, current opt-in would need to supply an immutable local snapshot: nonzero exact media and artist keys, optional **verified** recording identity, per-media availability, per-recording block and local-history status. Media and recording key namespaces are separate; an artist or normalized title never establishes recording equivalence. Numeric keys must refer to the same scope throughout; never truncate hashes to construct identity. The order of catalog rows is immaterial.

Each input list has an explicit provenance. Only user-authored local or specifically licensed offline material may be passed. Calling something “licensed” does not create that license: the producer has to prove it. Existing provider responses and unknown provenance are inert even if already cached, and an unapproved authority catalog fails the whole request. No implicit reuse of Room history, history backup, account synchronization, remote URLs, model weights, or network results. Artist-only resemblance is not playability.

- **Recent-session related:** an approved, pre-ranked list for a specific local seed. Its producer must verify the time cutoff, chosen session and order before asking for a snapshot.
- **Long-taste related:** an independent, approved list for a distinct, eligible seed. Two media encodings with the same trusted recording key count as *one* seed. The recent lane wins the tie. Inactive/missing seeds cannot activate their lane; seed recordings of active lanes are never themselves returned.
- **Unheard in the known local library:** a pre-ranked, eligible local/library source with positive evidence of *unheard in the permitted local history*. “No history provided” is unknown, not unheard. These are not claims about lifetime listening, artist novelty or provider discovery.

The producer owns evidence for as-of rights, exposure, provenance, seed history and temporal separation. The composer does not know time, source documentation or listener intent and cannot infer them. On policy or profile change discard outstanding snapshots; recheck current rights and restrictions at any later display or manual play. A returned key is never authorization to stream.

## Frozen schedule and limits

Up to 20 requested slots repeat `recent, taste, library, recent, taste, recent, library, taste, recent, library`. Thus ten slots reserve four/three/three. This is **one preregistered experimental preset**, not an optimized or validated default. Within each lane scan downward, preserving rank, until the next eligible new recording is found. If none qualifies for a reserved slot, omit it. No quota redistribution, replay filler or provider fallback. With no valid seeds a full ten-slot experiment can return at most three library tracks; with limit one it can return none. A shorter list is an intentional and observable tradeoff, not proof that the listener has no other music.

Use at most 256 keys per approved lane and 1,024 catalog entries (including authoritative alias/policy rows). Return at most two recordings per known artist. Missing keys, unknown/zero artist, conflicting artist across trusted aliases, blocked or unknown policy, heard/unknown history, unavailability and duplicates are not accepted. A block or hearing status propagates across all listed trusted aliases, including out-of-lane aliases. Availability belongs to the exact media variant: an available eligible alternative may still qualify. The producer must supply complete denial/history policy for the supplied identities; omitting an alias is not permission. Repeated media keys or malformed identities in the authority catalog fail the entire input; duplicate candidate occurrences never get a second vote.

## Verification and release gate

Run `cargo test --locked --manifest-path rust/player/Cargo.toml --test discovery_composition`. Tests exercise exact lane order, insufficient eligible candidates, strict IDs, cross-lane seed aliases, explicit prohibition on provider data, missing and contradictory metadata, bounds, artist caps, cross-alias denials and negative cases. All test inputs are invented.

The earlier [chronological candidate-source audit](../../benchmarks/local-recommendation/retrieval/RESULTS.md) and [ranked replay comparison](../../benchmarks/local-recommendation/retrieval/RANK-SANITY.md) did **not** evaluate this composer: extra repeat candidates improved familiarity, not previously unheard discovery. Public scrobbles do not contain the as-of eligible source lists or exposures that would settle this question. Compare this fixed preset against each source alone and equal round-robin on matched candidates, track returned list sizes as well as end-to-end discovery outcomes, and obtain independent chronological/listener and device evidence before considering any product integration. Frozen ordering, alias and reject fixtures are correctness evidence only.
