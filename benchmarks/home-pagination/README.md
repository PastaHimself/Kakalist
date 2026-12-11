# Home pagination: matched source microbenchmark

When Home receives a scroll update, should it load more? We benchmark that actual Kotlin decision, not a clone of its logic or a rendering API. Each version of the entire production [HomeChipFeed.kt in upstream Metrolist](https://github.com/MetrolistGroup/Metrolist/blob/4d4df6beedfaaef8f2ce3409e75067096d0bf560/shared/src/commonMain/kotlin/com/metrolist/shared/viewmodels/HomeChipFeed.kt) and [the same file in Kakalist](https://github.com/PastaHimself/Kakalist/blob/2e156d87590538a3c1ed6a18d4f18f33ac1724ff/shared/src/commonMain/kotlin/com/metrolist/shared/viewmodels/HomeChipFeed.kt) is read from the pinned Git object and compiled separately. Comparison uses the original revision from which this fork's migration work began, **not necessarily the latest Metrolist release or the version on a particular phone**.

Both arms call the same public decision method through the same fixture, with identical compiler, dependency classpath, cached shared data model and JVM. Only the pinned production source file changes. These are isolated component runs, not separately compiled whole apps. This is Kotlin in both arms: Rust is not the reason for the difference.

## Results

Median of the four independent process medians, for each batch of 4,000 calls:

| Scenario | Metrolist / Kakalist time | Metrolist / Kakalist thread allocation | Metrolist / Kakalist chip reads | Positive fetch decisions in either version |
|---|---:|---:|---:|---:|
| Away from end, no cursor | 3.996 / 0.134 ms | 14,752,000 / 0 bytes | 96,000 / 0 | 0 |
| At edge, no cursor | 5.055 / 0.256 ms | 14,752,000 / 3,832 bytes | 96,000 / 24 | 1 |
| At edge, known cursor | 0.082 / 0.182 ms | 128,000 / 32 bytes | 0 / 0 | 1 |

The original builds a chip eligibility key even when a scroll is nowhere near the end. The fork checks whether a decision is needed before calculating the key, then reuses that key for the unchanged state. In the control scenario neither implementation scans chips: **the fork allocates less but takes longer on this host**. Direct calls intentionally omit both apps’ outer Compose subscriptions. A collection of 4,000 updates to the same snapshot amplifies the work for measurement; it is **not** an estimate of requests, time or allocations during a typical swipe. Changing feed states invalidate the fork’s cache. JVM allocation is bytes allocated by this thread, not retained heap or device RAM.

## Sample design

- 24 distinct synthetic category chips; 12 already used. No account, network, player, images or identifying data. Same immutable snapshot per batch; monotonically increasing scroll revision. Fresh trigger/state each measured batch. The fixture fails if the visible decision count differs from the expected count.
- Four fresh JVM processes per revision (A B B A B A A B). Per process, six warm-up batches and six measured batches in each of the three scenarios. All 144 measured samples retained; no outlier removal. JVM JIT and GC are enabled. Measurements within one process are not independent; report medians across the four process medians, not confidence intervals.
- Recorded on Linux x86_64 virtual Intel Xeon Skylake, Temurin 25.0.5.1, Kotlin 2.5.0, JVM target 17; heap 96–192 MiB, JVM ActiveProcessorCount=2 (not CPU affinity). Timings are descriptive; co-tenancy, JIT, allocations and GC can vary. Counted list reads are an instrument and are included in both timings.
- [Raw measurements](results/samples.csv) SHA-256: `4be8b2c7bee604a00aa473c4b07f49b7244aa3ddec1bcd1a29236e89a7e93202`. [Chart generator](chart.py) uses one zero-based linear scale and standard-library Python.

## Reproduce

From the full Kakalist repository with both commits present (not an archive/shallow clone), use the benchmark branch based on 2e156d8, its compatible JDK 25 desktop toolchain, and Python 3. To generate only the graph from the published CSV, use `python3 benchmarks/home-pagination/chart.py`. To repeat the measurement on your hardware:

```bash
export HOME_BENCH_OUT="$(mktemp -d)"
./gradlew -I benchmarks/home-pagination/classpath.init.gradle :desktopApp:homeBenchClasspath :shared:desktopJar
export APP_CP="$(cat "$HOME_BENCH_OUT/app.cp")" COMPILER_CP="$(cat "$HOME_BENCH_OUT/compiler.cp")"
export SHARED_JAR="$PWD/shared/build/libs/shared-desktop.jar"
test -s "$SHARED_JAR"
bash benchmarks/home-pagination/run.sh "$HOME_BENCH_OUT/results"
python3 benchmarks/home-pagination/chart.py "$HOME_BENCH_OUT/results"
```

The Gradle setup requires the project's normal SDK/build prerequisites and may resolve dependencies; use an existing matching cached classpath instead if available. The measured run used the latter route. Set JAVA to the full Java executable path if it isn't on PATH. The measurement script makes no network requests and writes to the selected output and a temporary directory. Repeated run times should not be expected to match exactly.

**Not measured:** app launch, frame deadlines, actual per-swipe chip checks, recommendation quality, streaming, user-perceived lag, battery or phone memory. A fair Android comparison requires matched release-like builds, device, refresh rate, content, traversal and image-cache state.
