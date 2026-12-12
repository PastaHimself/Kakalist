# Preserve retrace and source-context metadata. Libraries provide their own
# consumer rules; app code is referenced directly or rooted by the manifest.
-keepattributes SourceFile,LineNumberTable

# Keep real class and method names so user-submitted crash reports are readable
# without the private R8 mapping. Shrinking and optimization stay enabled.
-dontobfuscate

# Ktor's optional IntelliJ debugger detector references desktop-only JMX APIs.
-dontwarn java.lang.management.ManagementFactory
-dontwarn java.lang.management.RuntimeMXBean

# Ktor 3.6.0's unused named-module loader and receive(KClass) overload.
# Keep this list narrow so new reflection helper classes fail the release build.
-dontwarn kotlin.reflect.full.KCallables
-dontwarn kotlin.reflect.full.KClasses
-dontwarn kotlin.reflect.full.KClassifiers
-dontwarn kotlin.reflect.jvm.ReflectJvmMapping

# ScrobbleManager uses coroutine lambdas that R8 may strip as unreachable.
-keep class com.metrolist.shared.scrobble.ScrobbleManager$** { *; }

# PrivilegedInstaller reaches Shizuku's private newProcess through reflection.
-keepclassmembers class rikka.shizuku.Shizuku {
    private static rikka.shizuku.ShizukuRemoteProcess newProcess(java.lang.String[], java.lang.String[], java.lang.String);
}

# Stable private JNI entry point for the optional byte-array playlist parser.
-keep class com.metrolist.shared.playlistimport.RustPlaylistNative { native <methods>; }

# Versioned Rust occurrence planner, invoked through JNI only in opt-in builds.
-keep class com.metrolist.shared.playback.RustQueueNative { native <methods>; }
-keep class com.metrolist.shared.playlistimport.RustOfflineSessionNative { native <methods>; }

# Numeric-only JNI, invoked only on the recommendation worker after explicit consent.
-keep class com.metrolist.shared.recommendations.RustRecommendationNative { native <methods>; }
