package com.metrolist.shared.recommendations

import java.util.ArrayDeque
import java.util.UUID
import java.util.concurrent.Executor
import java.util.concurrent.RejectedExecutionException

/**
 * One owner, one serial worker, one active native call and one replaceable pending rank request.
 * No global history. A disabled owner never opens a file, loads JNI, allocates a thread, or
 * invokes a catalog supplier. Callbacks do not wait for disk/native computation.
 *
 * Not enabled by default and deliberately not attached to any playback/Home consumer yet.
 */
internal class RecommendationWorker(
    private val vault: PrivateTasteVault,
    private val executor: Executor,
    private val loadBackend: () -> RankBackend?,
) {
    class Lease internal constructor(internal val permit: PrivateTasteVault.Permit)
    data class Source(val catalog: Long, val eligibility: Long, val period: Long)
    /** A cold worker gets an already bounded, filtered snapshot, never a catalog scanner. */
    data class Pool(val rows: List<NativeCandidate>, val blocked: Set<String>)
    private data class Event(val lease: Lease, val key: NativeKey, val seconds: Long,
                             val action: Int, val origin: Int, val end: Int, val ms: Long, val duration: Long)
    private data class Job(val lease: Lease, val source: Source, val surface: RecommendationSurface,
                           val limit: Int, val seconds: Long, val pool: () -> Pool)
    private data class Cached(val source: Source, val limit: Int, val ids: List<String>)
    private val lock = Any()
    private var lease: Lease? = null
    private var needsLoad = false
    private var rejected = false
    private var lastSeq = 0L
    private var loaded = false
    private var erasing = false
    private var eraseRequested = false
    private var eraseFailed = false
    private var running = false
    private var history: List<LocalObservation> = emptyList()
    private var latest: Job? = null
    private var pending: Job? = null
    private val events = ArrayDeque<Event>()
    private val cache = mutableMapOf<RecommendationSurface, Cached>()

    /** scope is a random, profile-bound consent generation. Not an account name or a media ID. */
    fun grant(scope: UUID): Lease? = synchronized(lock) {
        if (lease != null || erasing) return null
        val p = vault.grant(scope) ?: return null
        val l = Lease(p)
        lease = l; rejected = false; lastSeq = 0L; needsLoad = true
        if (!scheduleLocked()) {
            needsLoad = false; lease = null
            vault.abandonUnstarted(p)
            return null
        }
        l
    }

    /** Invalidate visible eligibility synchronously; queued work cannot write or publish afterward. */
    enum class Revocation { NotOwner, PendingDiskErase, RetryDiskErase }
    enum class Erasure { Settled, Pending, RetryRequired }
    fun erasure(): Erasure = synchronized(lock) {
        if (!erasing) Erasure.Settled else if (eraseFailed) Erasure.RetryRequired else Erasure.Pending
    }
    fun revoke(l: Lease): Revocation = synchronized(lock) {
        if (lease !== l) return Revocation.NotOwner
        if (!vault.revoke(l.permit)) return Revocation.NotOwner
        lease = null
        history = emptyList(); cache.clear(); events.clear()
        pending = null; latest = null; needsLoad = false; loaded = false
        erasing = true; eraseFailed = false; eraseRequested = true
        if (!scheduleLocked()) {
            eraseFailed = true; eraseRequested = false
            return Revocation.RetryDiskErase
        }
        Revocation.PendingDiskErase
    }
    /** A failed erase is never considered a successful reset; retries are explicit and bounded. */
    fun retryErase(): Boolean = synchronized(lock) {
        if (!erasing || !eraseFailed || eraseRequested) return false
        eraseFailed = false; eraseRequested = true
        if (!scheduleLocked()) {
            eraseFailed = true; eraseRequested = false
            return false
        }
        true
    }

    /** Enqueue a tiny event; the source must have captured the lease at occurrence time.
     * Full queue drops input; never block playback. Do not populate action/origin/end from guesses. */
    fun record(l: Lease, sequence: Long, key: NativeKey, seconds: Long, action: Int, origin: Int, end: Int,
               audibleMs: Long, durationMs: Long): Boolean = synchronized(lock) {
        if (lease !== l || rejected || sequence <= lastSeq || events.size >= 96 || !key.valid() || seconds < 0) return false
        val previousSeq = lastSeq
        lastSeq = sequence
        events.addLast(Event(l,key,seconds,action,origin,end,audibleMs,durationMs))
        if (!scheduleLocked()) {
            events.removeLast(); lastSeq = previousSeq
            return false
        }
        true
    }

    /** Catalog/rights revision must change when eligibility changes. period is a daily bucket
     * for Mix, or an explicitly invalidated time bucket for other surfaces. */
    fun request(l: Lease, source: Source, surface: RecommendationSurface, limit: Int, nowSeconds: Long,
                pool: () -> Pool): Boolean = synchronized(lock) {
        if (lease !== l || rejected || limit !in 1..20 || nowSeconds < 0) return false
        val c = cache[surface]
        if (c != null && c.source == source && c.limit == limit) return true
        val j = latest
        if (j != null && j.lease === l && j.source == source && j.surface == surface && j.limit == limit) return true
        cache.remove(surface)
        Job(l,source,surface,limit,nowSeconds,pool).also { latest = it; pending = it }
        if (!scheduleLocked()) { latest = null; pending = null; return false }
        true
    }

    /** O(top K); call at actual consumption, not just during inference. False means pending /
     * invalid / disabled. True + empty is an authoritative valid empty, not a fallback request. */
    fun publish(l: Lease, source: Source, surface: RecommendationSurface, limit: Int,
                stillAllowed: (String) -> Boolean, consume: (List<String>) -> Unit): Boolean = synchronized(lock) {
        if (lease !== l) return false
        val c=cache[surface] ?: return false
        if (c.source != source || c.limit != limit) return false
        vault.publishIfCurrent(l.permit) { consume(c.ids.filter(stillAllowed)) }
    }

    // Only the single drain runnable is ever submitted. Use an asynchronous process-owned executor.
    private fun scheduleLocked(): Boolean {
        if (running) return true
        running = true
        return try {
            executor.execute(::drain)
            true
        } catch (_: RejectedExecutionException) {
            running = false
            false
        }
    }
    private sealed interface Work {
        data object Erase: Work
        data class Load(val l: Lease): Work
        data class Batch(val l: Lease, val batch: List<Event>, val initial: List<LocalObservation>): Work
        data class Rank(val job: Job, val rows: List<LocalObservation>): Work
    }
    private fun next(): Work? = synchronized(lock) {
        if (eraseRequested) { eraseRequested=false; return Work.Erase }
        val l=lease
        if (l!=null && needsLoad) { needsLoad=false; return Work.Load(l) }
        if (l!=null && loaded && events.isNotEmpty()) {
            val batch=events.toList(); events.clear(); return Work.Batch(l,batch,history)
        }
        val j=pending
        if (l!=null && loaded && j!=null) {
            pending=null; return Work.Rank(j,history)
        }
        running=false
        null
    }
    private fun drain() {
        while (true) {
            val w=next() ?: return
            try { perform(w) } catch (_: RuntimeException) {
                // Unexpected adapter/executor exceptions fail closed, never strand the drain.
                // JVM Errors, including OOM, are not ordinary recommendation fallbacks.
                synchronized(lock) {
                    when(w) {
                        is Work.Rank -> if(latest === w.job) latest=null
                        is Work.Load -> if(lease === w.l) {rejected=true;loaded=false;events.clear();pending=null;latest=null}
                        Work.Erase -> { erasing=true; eraseFailed=true }
                        is Work.Batch -> Unit
                    }
                }
            }
        }
    }
    private fun perform(w: Work) {
        when(w) {
            Work.Erase -> {
                val ok=vault.eraseOnWorker()
                synchronized(lock) { erasing=!ok; eraseFailed=!ok }
            }
            is Work.Load -> {
                val r=vault.readOnWorker(w.l.permit)
                synchronized(lock) {
                    if (lease === w.l) {
                        loaded=r is PrivateTasteVault.Read.Missing || r is PrivateTasteVault.Read.Found
                        history=(r as? PrivateTasteVault.Read.Found)?.observations.orEmpty()
                        // Malformed/wrong scope must not be overwritten with a new empty profile.
                        if (!loaded) { rejected=true; events.clear(); pending=null; latest=null }
                    }
                }
            }
            is Work.Batch -> {
                val backend=loadBackend() ?: return
                val additions=w.batch.mapNotNull { e ->
                    if (!vault.allowed(e.lease.permit)) return@mapNotNull null
                    val signal=backend.classify(e.action,e.origin,e.end,e.ms,e.duration)
                    if (signal in 1..6) LocalObservation(e.key,signal,e.seconds) else null
                }
                if (additions.isEmpty()) return
                val rows=(w.initial+additions).takeLast(96)
                if (vault.writeOnWorker(w.l.permit,rows)) synchronized(lock) {
                    if (lease === w.l) {
                        history=rows
                        // A Daily Mix stays fixed for this day+catalog+policy+consent lifetime.
                        cache.keys.removeAll { it != RecommendationSurface.Mix }
                    }
                }
            }
            is Work.Rank -> {
                val j=w.job
                val result=try {
                    if (!vault.allowed(j.lease.permit)) null else {
                        val source=j.pool()
                        if (source.blocked.size>352 || source.rows.size>256) null else {
                            val pool=Pool(source.rows.toList(),source.blocked.toSet())
                            val frame=RecommendationFrame.build(pool.rows,w.rows,pool.blocked::contains,j.surface,j.limit,j.seconds)
                            val indices=frame?.takeIf { vault.allowed(j.lease.permit) }?.let { loadBackend()?.rank(it) }
                            RecommendationFrame.mapChecked(pool.rows,indices,j.limit) { it !in pool.blocked }
                        }
                    }
                } catch (_: IllegalArgumentException) { null } catch (_: IllegalStateException) { null }
                synchronized(lock) {
                    if (latest === j && lease === j.lease) {
                        latest=null
                        if (result != null && (events.isEmpty() || j.surface == RecommendationSurface.Mix)) cache[j.surface]=Cached(j.source,j.limit,result.toList())
                    }
                }
            }
        }
    }
}
