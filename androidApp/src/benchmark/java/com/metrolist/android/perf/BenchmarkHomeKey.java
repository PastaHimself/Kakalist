package com.metrolist.android.perf;

import com.metrolist.innertubex.InnerTube;
import com.metrolist.shared.viewmodels.HomeViewModelKt;

/** Benchmark-only JVM bridge; direct call is safe for R8 unlike a reflective lookup. */
public final class BenchmarkHomeKey {
    private BenchmarkHomeKey() {}
    public static String derive(InnerTube.SessionSnapshot signedOut) {
        return HomeViewModelKt.homeCacheSessionKey(signedOut);
    }
}
