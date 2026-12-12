# Late Home control (diagnostic-only, do not merge)

One owner-fork draft, from the pinned #8 base 1c8951f7, can run this on a disposable loopback-only
API 35 x86_64 emulator. The source overlay is the exact private v3 debug probe (d156ff7), **not**
a fix or release artifact. Its hash and applied Git tree are verified before assembly. The base app
has no timing/wait feature in this branch's normal builds. Existing workflows are untouched.
Only generated local tracks without artwork are seeded; no network, accounts, recommendation or
playback actions during measurement. Dependencies are resolved before isolating the emulator.

The instrumentation test overrides only the settings object in a fresh test process, using its own
temporary profile. It blocks one background cache read, **not** the UI thread, until the visible
loading semantics straddle a natural hardware frame commit, with no populated shelf or track. It
then releases immediately or 5.5 seconds after that commit, observing the usual ViewModel and
Compose paths. No injected gestures, screen captures, forced redraws or private histories.
The 96-item case contains eight 12-track shelves; the 288 case has eight 24-track shelves and
four additional 24-track groups. Both include the original 24 synthetic filter chips.

The order is immediate/96, held/288, held/96, immediate/288, no-shelf/96 (20-second capture
limit), recreate-during-hold/96. Each is a separate process after reseeding the disposable app.
The process is cold; installation, resources and JIT conditions are **not** guaranteed cold.
This tests signal integrity, not a population estimate or a timing threshold. Computing snapshots,
blocking a background worker, polling and the unminified instrumented build can themselves alter
scheduling. Android reports first observed layout and frame timing, not physical presentation.

Run `python3 -B scripts/home_late/test_control.py` for offline host-only status grading checks.
A valid positive trial requires a gated cache publication, a visible synthetic track, a regular
post-shelf frame, root draw coverage and a full two-second follow-up; an unattributed interval
is not an identified cause. Rolled-over early shimmer may be marked unknown, but not the selected
near-shelf frame. A nearest frame is explicitly not a crossing. Equal viewport digests are
required within each size. A rejected or unfinished trial is not evidence that startup is smooth.
Only a complete marker and all passing controls qualify. Aggregate synthetic reports and build
hashes expire after one day. No APK, screenshot, trace or raw logging is uploaded.
