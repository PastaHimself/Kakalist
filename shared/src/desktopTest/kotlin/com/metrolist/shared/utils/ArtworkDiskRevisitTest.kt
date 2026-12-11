@file:OptIn(coil3.annotation.InternalCoilApi::class)
package com.metrolist.shared.utils

import coil3.Image
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.decode.DataSource
import coil3.disk.DiskCache
import coil3.intercept.Interceptor
import coil3.network.CacheNetworkResponse
import coil3.network.NetworkResponse
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.size.Size
import java.nio.file.Files
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.runBlocking
import okio.Path.Companion.toOkioPath
import org.jetbrains.skia.Canvas
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Real interception + ephemeral Coil disk cache, fixed successful decode, and no transport. */
class ArtworkDiskRevisitTest {
    @Test fun oneDiskSnapshotPerRevisitedCover() = runBlocking {
        val dir=Files.createTempDirectory("home-disk-revisit")
        val disk=DiskCache.Builder().directory(dir.toOkioPath()).maxSizeBytes(8L*1024*1024).build()
        val opens=AtomicInteger()
        val cache=object : DiskCache by disk {
            override fun openSnapshot(key:String): DiskCache.Snapshot? {
                opens.incrementAndGet()
                return disk.openSnapshot(key)
            }
        }
        val real=ImageLoader.Builder(PlatformContext.INSTANCE).diskCache(cache).build()
        val probe=ArtworkSizingInterceptor({true}) { real }
        val bitmap=object: Image {
            override val width=256
            override val height=256
            override val size=256L*256*4
            override val shareable=true
            override fun draw(canvas:Canvas)=Unit
        }
        val urls=List(96) { "https://lh3.googleusercontent.com/fixture-$it=w256-h256" }
        var decodes=0
        fun chain(req:ImageRequest): Interceptor.Chain = object:Interceptor.Chain {
            override val request=req
            override val size=Size(256,256)
            override fun withRequest(request:ImageRequest)=chain(request)
            override fun withSize(size:Size)=error("unexpected resize")
            override suspend fun proceed(): SuccessResult {
                // A fixed 256px disk result, not a network call or a timed bitmap decode.
                decodes++
                return SuccessResult(bitmap,request,DataSource.DISK,diskCacheKey=request.data.toString())
            }
        }
        try {
            for(url in urls) {
                val key=bucketedArtworkUrl(url,256)
                val e=checkNotNull(disk.openEditor(key))
                cache.fileSystem.write(e.metadata){CacheNetworkResponse.writeTo(NetworkResponse(code=200),this)}
                cache.fileSystem.write(e.data){writeUtf8("fixture")}
                e.commit()
            }
            urls.forEach { url -> assertTrue(probe.intercept(chain(ImageRequest.Builder(PlatformContext.INSTANCE).data(url).build())) is SuccessResult) }
            assertEquals(96,decodes)
            assertEquals(96,opens.get(),"One availability check per cover; no second lookup to verify unnecessary refresh")
        } finally {
            real.shutdown();disk.shutdown();dir.toFile().deleteRecursively()
        }
    }
}
