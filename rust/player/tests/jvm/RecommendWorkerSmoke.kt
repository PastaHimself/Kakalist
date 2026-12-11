package com.metrolist.shared.recommendations

import java.io.File
import java.nio.file.Files
import java.util.ArrayDeque
import java.util.UUID
import java.util.concurrent.Executor

/** Host/JNI smoke with local synthetic IDs only. No Android device or playback network claim. */
fun main(args: Array<String>) {
    check(args.size == 1)
    val native = checkNotNull(RustRecommendationNative.forHostTest(args[0]))
    check(native.classify(3,2,1,60000,60000)==5)
    val dir=Files.createTempDirectory("kakalist-recommend-smoke").toFile()
    try {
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
        // Simulate process restart: wrong persistent namespace must not read the file.
        val next=vault(); val wrong=checkNotNull(next.grant(UUID.randomUUID()))
        check(next.readOnWorker(wrong) == PrivateTasteVault.Read.Invalid)
        val file=File(dir,"active.v1");val before=file.readBytes()
        file.writeBytes(before.copyOf(before.size-1));check(v.readOnWorker(p)==PrivateTasteVault.Read.Invalid)
        file.writeBytes(ByteArray(32769));check(v.readOnWorker(p)==PrivateTasteVault.Read.Invalid)
        file.writeBytes(before)
        v.revoke()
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
            check(worker.revoke(l));RecommendationWorker.Pool(pool,emptySet())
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
        println("PASS: actual JVM/JNI ranking, coalescing, scope, bytes, purge, empty and stale publication")
    } finally {dir.deleteRecursively()}
}
