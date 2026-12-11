package com.metrolist.shared.recommendations

import java.io.File
import java.nio.file.Files
import java.util.ArrayDeque
import java.util.UUID
import java.util.concurrent.Executor

/** Host/JNI smoke with local synthetic IDs only. No Android device or playback network claim. */
fun main(args: Array<String>) {
    if (args.size == 3 && args[0] == "--crash-before-erase") {
        val root = File(args[1])
        val v = PrivateTasteVault.isolatedForTest { root }
        val permit = checkNotNull(v.grant(UUID.fromString(args[2])))
        check(v.writeOnWorker(permit, listOf(LocalObservation(NativeKey("synthetic","artist"),4,1))))
        check(v.revoke(permit))
        // Dedicated child only: no finally hooks or disk erase, like OS process death.
        Runtime.getRuntime().halt(23)
    }
    check(args.size == 1)
    val native = checkNotNull(RustRecommendationNative.forHostTest(args[0]))
    check(native.classify(3,2,1,60000,60000)==5)
    val dir=Files.createTempDirectory("kakalist-recommend-smoke").toFile()
    try {
        val crashRoot=File(dir,"crash")
        val past=UUID.randomUUID()
        val javaBin=File(System.getProperty("java.home"),"bin/java").absolutePath
        val child=ProcessBuilder(javaBin,"-Xmx96m","-cp",System.getProperty("java.class.path"),
            "com.metrolist.shared.recommendations.RecommendWorkerSmokeKt","--crash-before-erase",
            crashRoot.absolutePath,past.toString()).inheritIO().start()
        check(child.waitFor(15,java.util.concurrent.TimeUnit.SECONDS) && child.exitValue()==23)
        check(File(crashRoot,"active.v1").exists())
        val afterCrash=PrivateTasteVault.isolatedForTest { crashRoot }
        val again=checkNotNull(afterCrash.grant(past))
        check(afterCrash.readOnWorker(again)==PrivateTasteVault.Read.Missing)
        check(!File(crashRoot,"active.v1").exists())
        val scope=UUID.randomUUID()
        var accesses=0
        fun vault()=PrivateTasteVault.isolatedForTest { accesses++;dir }
        val v=vault()
        val p=checkNotNull(v.grant(scope))
        val bad=checkNotNull(vault().grant(UUID.randomUUID()))
        check(v.readOnWorker(bad) == PrivateTasteVault.Read.Denied)
        check(!v.writeOnWorker(bad,emptyList()) && accesses==0)
        val observations=listOf(LocalObservation(NativeKey("historyKey","artistA"),4,21))
        check(v.writeOnWorker(p,observations))
        check((v.readOnWorker(p) as PrivateTasteVault.Read.Found).observations==observations)
        val file=File(dir,"active.v1");val before=file.readBytes()
        file.writeBytes(before.copyOf(before.size-1));check(v.readOnWorker(p)==PrivateTasteVault.Read.Invalid)
        file.writeBytes(ByteArray(32769));check(v.readOnWorker(p)==PrivateTasteVault.Read.Invalid)
        file.writeBytes(before)
        check(!v.revoke(bad))
        check(v.revoke(p))
        // Simulate process death AFTER RAM invalidation but BEFORE scheduled erase succeeds.
        // Even presenting the old persistent UUID must not restore prior-process data.
        val temp=File(dir,"active.tmp")
        temp.writeBytes(before)
        val restarted=vault()
        val restartPermit=checkNotNull(restarted.grant(scope))
        check(restarted.readOnWorker(restartPermit)==PrivateTasteVault.Read.Missing)
        check(!file.exists() && !temp.exists())

        check(!v.writeOnWorker(p,observations) && !v.publishIfCurrent(p){ error("stale") })
        check(v.grant(scope)==null);check(v.eraseOnWorker());check(!file.exists())
        val tasks=ArrayDeque<Runnable>()
        var rankCalls=0
        val backend=object:RankBackend {
            override fun classify(action:Int,origin:Int,end:Int,audibleMs:Long,durationMs:Long)=native.classify(action,origin,end,audibleMs,durationMs)
            override fun rank(frame:LongArray):IntArray? {rankCalls++;return native.rank(frame)}
        }
        val worker=RecommendationWorker(vault(),Executor { tasks.add(it) }) {backend}
        val l=checkNotNull(worker.grant(UUID.randomUUID()))
        val s=RecommendationWorker.Source(1,1,1)
        val pool=listOf(NativeCandidate(NativeKey("B","artistB"),1,1),NativeCandidate(NativeKey("A","artistA"),1,1))
        val key=NativeKey("old","artistA")
        check(worker.record(l,1,key,1,3,1,1,60000,60000))
        check(!worker.record(l,1,key,1,3,1,1,60000,60000))
        repeat(128) { i -> check(worker.request(l,s.copy(catalog=i.toLong()),RecommendationSurface.Home,2,3) {
            check(i==127);RecommendationWorker.Pool(pool,emptySet())
        }) }
        check(tasks.size==1);tasks.removeFirst().run();check(tasks.isEmpty() && rankCalls==1)
        val current=s.copy(catalog=127)
        var got=listOf<String>()
        check(worker.publish(l,current,RecommendationSurface.Home,2,{true}){got=it});check(got==listOf("A","B"))
        check(worker.publish(l,current,RecommendationSurface.Home,2,{false}){got=it});check(got.isEmpty())
        check(!worker.publish(l,s,RecommendationSurface.Home,2,{true}){error("stale")})
        check(worker.request(l,current,RecommendationSurface.Home,2,3){error("cached")});check(tasks.isEmpty())
        // All-denied is valid-empty, not a request for fallback.
        check(worker.request(l,s,RecommendationSurface.Discovery,2,4){RecommendationWorker.Pool(pool,setOf("A","B"))})
        tasks.removeFirst().run()
        check(worker.publish(l,s,RecommendationSurface.Discovery,2,{true}){got=it} && got.isEmpty())
        // Consent revoked during supplier execution: stale in-flight result cannot be published.
        check(worker.request(l,s,RecommendationSurface.Autoplay,2,4){
            check(worker.revoke(l)==RecommendationWorker.Revocation.PendingDiskErase);RecommendationWorker.Pool(pool,emptySet())
        })
        tasks.removeFirst().run()
        check(!worker.publish(l,s,RecommendationSurface.Autoplay,2,{true}){error("stale")})
        check(!file.exists())
        val count=accesses
        check(!worker.record(l,9,key,9,1,1,1,1,1))
        check(!worker.request(l,s,RecommendationSurface.Home,2,9){error("disabled")})
        check(count==accesses && tasks.isEmpty())
        // Native ties use sorted stable media keys, not provider list order.
        val out=RecommendationFrame.build(pool,emptyList(),{false},RecommendationSurface.Home,2,3)!!
        val rev=pool.reversed()
        val out2=RecommendationFrame.build(rev,emptyList(),{false},RecommendationSurface.Home,2,3)!!
        check(RecommendationFrame.mapChecked(pool,native.rank(out),2){true}==listOf("A","B"))
        check(RecommendationFrame.mapChecked(rev,native.rank(out2),2){true}==listOf("A","B"))
        check(RecommendationFrame.mapChecked(pool,intArrayOf(0,0),2){true}==null)
        // A rejecting executor must not orphan a permit, queue or cleanup, including first grant.
        var reject=true
        val rt=ArrayDeque<Runnable>()
        val rejecting=RecommendationWorker(vault(),Executor {
            if (reject) throw java.util.concurrent.RejectedExecutionException()
            rt.add(it)
        }) {backend}
        check(rejecting.grant(scope)==null)
        reject=false
        val lite=checkNotNull(rejecting.grant(scope))
        rt.removeFirst().run()
        reject=true
        check(!rejecting.record(lite,1,key,1,1,1,1,1,1))
        check(!rejecting.request(lite,s,RecommendationSurface.Home,2,1){error("rejected")})
        reject=false
        check(rejecting.record(lite,1,key,1,1,1,1,1,1))
        rt.removeFirst().run();check(file.exists())
        reject=true
        check(rejecting.revoke(lite)==RecommendationWorker.Revocation.RetryDiskErase)
        check(rejecting.erasure()==RecommendationWorker.Erasure.RetryRequired)
        check(!rejecting.retryErase() && rejecting.grant(scope)==null)
        reject=false
        check(rejecting.retryErase() && !rejecting.retryErase())
        rt.removeFirst().run()
        check(!file.exists() && rejecting.erasure()==RecommendationWorker.Erasure.Settled)
        check(rejecting.grant(UUID.randomUUID())!=null)
        println("PASS: actual JVM/JNI ranking, coalescing, scope, bytes, purge, empty and stale publication")
    } finally {dir.deleteRecursively()}
}
