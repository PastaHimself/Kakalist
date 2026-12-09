package com.metrolist.desktop.search

import com.metrolist.shared.model.AnonymousSearchRefused
import com.metrolist.shared.model.AnonymousSongSearch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** Separate, default-off opt-in; no credentials or service endpoint can be specified. */
internal object DesktopAnonymousSearch {
    private const val CAP = 16 * 1024 * 1024
    fun configured(setting: String? = System.getenv("KAKALIST_RUST_ANON_SEARCH_BIN")): AnonymousSongSearch? {
        if (setting.isNullOrBlank()) return null
        val bin = File(setting)
        if (!bin.isAbsolute || !bin.isFile || !bin.canExecute()) return null
        return AnonymousSongSearch { q, ver, hl, gl -> runInterruptible(Dispatchers.IO) { invoke(bin,q,ver,hl,gl) } }
    }

    internal fun command(bin: File): ProcessBuilder {
        val builder=ProcessBuilder(bin.absolutePath,"bridge-anon-search-v1").redirectError(ProcessBuilder.Redirect.DISCARD)
        // The native bridge needs no Git, provider, cloud, proxy or other inherited account/environment secrets.
        val env=builder.environment()
        val runtime=if (System.getProperty("os.name").startsWith("Windows",true)) env["SystemRoot"] else null
        env.clear()
        if (runtime!=null) env["SystemRoot"]=runtime
        return builder
    }

    private fun invoke(bin: File, query: String, version: String, hl: String, gl: String): String? {
        val fields=listOf(version,query,hl,gl).map { it.toByteArray(Charsets.UTF_8) }
        if (fields.zip(listOf(1..64,1..4096,1..40,0..2)).any { (b,range)->b.size !in range }) return null
        val p=command(bin).start()
        val pool=Executors.newFixedThreadPool(2){r->Thread(r,"kakalist-anonymous-transport").apply{isDaemon=true}}
        try {
            val write=pool.submit {DataOutputStream(p.outputStream).use { out ->
                out.write("KKAQS1\r\n".toByteArray(Charsets.US_ASCII))
                fields.forEach{out.writeInt(it.size);out.write(it)}
            }}
            val read=pool.submit<String?> {DataInputStream(p.inputStream.buffered()).use { input ->
                require(input.readNBytes(8).contentEquals("KKARS1\r\n".toByteArray(Charsets.US_ASCII)))
                val status=input.readUnsignedByte()
                val size=input.readInt()
                when(status){
                    0->{require(size in 1..CAP);val b=input.readNBytes(size);require(b.size==size && input.read()==-1);StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(b)).toString()}
                    1->{require(size in setOf(401,403,429) && input.read()==-1);throw AnonymousSearchRefused(size)}
                    2->{require(size==0 && input.read()==-1);null}
                    else->throw IOException("Invalid native response")
                }
            }}
            if (!p.waitFor(16,TimeUnit.SECONDS) || p.exitValue()!=0) return null
            write.get(1,TimeUnit.SECONDS)
            return try {read.get(1,TimeUnit.SECONDS)}catch(e:ExecutionException){val cause=e.cause;if(cause is AnonymousSearchRefused)throw cause;null}
        }finally{if(p.isAlive)p.destroyForcibly();pool.shutdownNow()}
    }
}
