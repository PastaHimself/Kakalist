# Local diagnostic candidate only: AndroidTest sampled stacks

Question: which code actually appears on the main Java stack during the large,
first populated Home root measure? Existing scheduling traces and aggregate
root CPU spans cannot answer that. No production, handset, release or AOT claim.
Local review candidate. The single proposed hosted workflow accepts only a
first-attempt owner-opened draft against the pinned fork branch. There is no profiler in the app APK. No permission,
provider, phone, system trace, profiling service, Android setting or package
change is part of this extension. No APK or raw trace is an output.

## Reproduction and isolation

* Use a disposable clean local clone of the fork at #11
  8971435157f5640e3048f280ca159140d27c2fc2 plus its exact submodules.
  Run its own unchanged scripts/home_late/apply.sh with an empty RUNNER_TEMP;
  this verifies the pinned v3 source tree before extension. Do **not** disable
  that script's ancestry checks or run it on a later tip. The workflow pins
  the scripts tree and detaches to the exact baseline before executing it. Copy only this
  scripts/home_sampling directory into the temporary tree, then run
  python3 -B scripts/home_sampling/stage.py once. It requires the exact test
  source hash and only modifies androidApp/src/androidTest. Existing v3 app
  sources are untouched. Compare against RUNNER_TEMP/home-v3.index excluding
  androidApp/src/androidTest, build the debug pair with the original v3 and
  both JNI flags, and run scripts/home_late/apks.sh for signer/ABI guards.
  Do not include an external profiling agent, debugger, or other method tracer.
* Pure host checks: python3 -B scripts/home_late/test_control.py and
  python3 -B scripts/home_sampling/test_sampling.py. Compile ArtStacks.kt
  and ArtStacksTest.kt together against Kotlin stdlib and JUnit 4.13.2;
  run org.junit.runner.JUnitCore com.metrolist.android.perf.ArtStacksTest.
  These test byte fixtures and receipts, not an actual Android profiler.
* The proposed job reuses #11's disposable hosted API 35 x86_64
  loopback-only emulator wrapper with the same fresh, offline, signed-out
  debug and AndroidTest pair. The sole controller substitution for its temporary copy
  is scripts/home_sampling/sampling.py with a fresh output directory instead
  of scripts/home_late/control.py; retain all timeout and cleanup guards.
  At most four cold processes, 96 synthetic entries, late gate only, OFF/ON/ON/OFF.
  No immediate, lifecycle, art, live-network or UI variants. Each iteration
  seeds the synthetic profile, force-stops before launching, then force-stops
  and clears only this disposable app in finally. No retry on rejection.
* Export at most build.json (commit and APK hashes only), aggregates.json
  and assessment.json (fixed enum counters,
  timing deltas, perturbation and a disposition). Never archive raw test output,
  reports, identifiers, digests, emulator files, traces, APKs, paths or logs.

## Timing, memory and privacy

After the existing natural skeleton commit and 5.5s barrier, the instrumentation
thread, not Main, arms the public Android Debug method sampling API before it
opens the background cache gate. Both arms have the same 15ms preparation pause
and 300ms trailing observation after shelf geometry. The sampler requests a
5ms interval, a 4 MiB event buffer and an independent 2s stop watchdog. Reject
late setup (>500ms), timeout, or stop completion later than 2.5s from arming
or 900ms after shelf. This is not a real-time watchdog: VM pauses or a hung
native call can stall it; the outer ADB timeout, force-stop/clear and disposable
AVD are independent fallbacks. No main-loop hook or artificial app sleeps.
The API briefly suspends app threads and records **the app process**, not just
Main. The 4 MiB limit is not a total memory cap. Android 15 ART can reserve
128 MiB of virtual per-thread buffers on x86_64, plus extras, distinct from
resident memory; thus the experiment is emulator-only, never an app feature.

The temporary path is in private cache. Open a reader and unlink immediately
after arming, before release and before ART writes through its already-open FD.
Abort if unlink fails. Stop in teardown even on exceptions. Decode after the
normal two-second v3 follow-up, reject files over 6 MiB, clear raw bytes and
close the reader. A process killed during arming is covered by the fresh-app
cleanup. No stack, thread name, method, file, PID, absolute time or arbitrary
text is included in the sampling receipt. All other app threads are discarded
by the decoder. Host validates the original receipt through the #11 grader
before retaining only allowlisted counts and relative times.

## Interpretation and rejection

The v3 peak root measure must fall after the cache commit and end by the first
observed shelf; the host checks visible synthetic rows and the same digest
across arms, paint, follow-up, deadline and loss gates. The decoder uses only
the conservative millisecond interior [peakStart + 1ms, peakStart + peakWall).
ART binary wall times must be monotonic and aligned to the arming bracket.
Reject format/clock mismatch, overflow, ambiguous main thread, malformed or
truncated records, invalid stack deltas, missing ActivityThread.main, or an
incomplete window. Only V1 nonstreaming records (v3 dual, v2 wall) supported.

Android 15 compares consecutive call stacks, emitting no change record at all
for an unchanged stack. Rebuild the stack with same-timestamp enters/exits;
count the deepest known application category and deepest known framework
category **separately** for each changed main stack. They are not paired.
Counts are neither complete samples, CPU shares, call counts nor causes.
Generic or absent labels are expected when subcomposition, inlining or lazy
work has no recognizable feature on stack. No native attribution. No ranking
by time. The 5ms request is not the observed sampling period.

Stop for sparse evidence (<8 changes, largest uncovered gap >60ms or >1/3 of
window including edges, <3 application or <4 framework matches). Reject
nonmatching clock formats, viewport differences, or >25% absolute paired
deviation on any of release-to-shelf, root wall or same-root CPU in either
adjacent OFF/ON comparison. These are conservative engineering cutoffs, not
significance tests. A named UI component must recur at least twice in both
ON windows. Even that supports only a candidate for a separate, unprofiled
experiment. Fail fast on the first invalid pair. No new handset capture or performance claim follows from a pass.

Sources: [SDK method](https://developer.android.com/reference/android/os/Debug#startMethodTracingSampling(java.lang.String,int,int)),
[Android 15 Debug bridge](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/android15-release/core/java/android/os/Debug.java#1363),
[ART stack changes and suspension](https://android.googlesource.com/platform/art/+/refs/heads/android15-release/runtime/trace.cc#501),
[header and monotonic origin](https://android.googlesource.com/platform/art/+/refs/heads/android15-release/runtime/trace.cc#1053),
[buffer pool](https://android.googlesource.com/platform/art/+/refs/heads/android15-release/runtime/trace.cc#1495),
[clock default](https://android.googlesource.com/platform/art/+/refs/heads/android15-release/runtime/runtime_globals.h#159).
