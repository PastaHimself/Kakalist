package com.metrolist.desktop.search

import com.metrolist.shared.model.AnonymousSearchRefused
import com.metrolist.shared.model.AnonymousSongSearch
import com.metrolist.shared.model.AnonymousPagedSearch
import com.metrolist.shared.model.AnonymousQueryScope
import com.metrolist.shared.model.RUST_ANON_CURSOR_PREFIX
import com.metrolist.shared.model.SearchFilter
import kotlinx.serialization.json.*
import java.util.UUID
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
        return Paged { s,c ->
            val body=buildJsonObject {put("v",2);put("query",s.query);put("filter",s.filter.name);put("version",s.version);put("hl",s.hl);put("gl",s.gl);put("cursor",c.orEmpty())}.toString().toByteArray(Charsets.UTF_8)
            if(body.size>95000)null else runInterruptible(Dispatchers.IO) { invoke(bin,body) }
        }
    }

    fun configuredBrowse(setting: String? = System.getenv("KAKALIST_RUST_PUBLIC_BROWSE_BIN")): com.metrolist.shared.model.AnonymousPublicBrowse? {
        val file = setting?.let(::File)?.takeIf { it.isAbsolute && it.isFile && it.canExecute() } ?: return null
        return com.metrolist.shared.model.AnonymousPublicBrowse { id, version, hl, gl ->
            val body = buildJsonObject { put("v", 1); put("id",id); put("version",version); put("hl",hl); put("gl",gl) }
                .toString().toByteArray(Charsets.UTF_8)
            if (body.size > 1024) null else runInterruptible(Dispatchers.IO) { invoke(file,body,"bridge-public-browse-v1") }
        }
    }

    /** Bound server cursors live only in memory; repeated provider cursors map to the same handle. */
    internal class Paged(
        private val now:()->Long=System::nanoTime,
        private val fetch:suspend (AnonymousQueryScope,String?)->String?,
    ):AnonymousPagedSearch{
        private data class Held(val scope:String,val cursor:String,val until:Long)
        private val cache=linkedMapOf<String,Held>()
        private fun tag(scope:AnonymousQueryScope):String {
            val h=java.security.MessageDigest.getInstance("SHA-256")
            for(s in listOf(scope.query,scope.filter.name,scope.version,scope.hl,scope.gl)){
                val b=s.toByteArray(Charsets.UTF_8);h.update(java.nio.ByteBuffer.allocate(4).putInt(b.size).array());h.update(b)
            }
            return java.util.HexFormat.of().formatHex(h.digest())
        }
        private var generation=0L
        @Synchronized override fun clearSession(){generation++;cache.clear()}
        @Synchronized private fun handle(scope:AnonymousQueryScope,c:String):String{
            require(c.isNotEmpty() && c.length<=32768 && c.all{it.code in 33..126})
            val t=now();cache.entries.removeIf{it.value.until<=t}
            cache.entries.firstOrNull{it.value.scope==tag(scope) && it.value.cursor==c}?.let{return it.key}
            if(cache.size>=64)cache.remove(cache.keys.first())
            val h=RUST_ANON_CURSOR_PREFIX+UUID.randomUUID().toString()
            cache[h]=Held(tag(scope),c,t+TimeUnit.MINUTES.toNanos(5));return h
        }
        @Synchronized override fun resolve(scope:AnonymousQueryScope,handle:String):String?=cache[handle]?.takeIf{it.scope==tag(scope) && it.until>now()}?.cursor
        override suspend fun firstPage(query:String,publicClientVersion:String,language:String,country:String)=page(AnonymousQueryScope(query,SearchFilter.SONG,publicClientVersion,language,country),null)
        override suspend fun page(scope:AnonymousQueryScope,ownProviderCursor:String?):String?{
            if(ownProviderCursor!=null && synchronized(this){cache.values.none{it.scope==tag(scope) && it.cursor==ownProviderCursor && it.until>now()}})return null
            val epoch=synchronized(this){generation}
            val doc=fetch(scope,ownProviderCursor)?:return null
            fun mask(v:JsonElement):JsonElement=when(v){
                is JsonObject->JsonObject(v.mapValues{(k,value)->if(k=="continuation")JsonPrimitive(handle(scope,value.jsonPrimitive.content))else mask(value)})
                is JsonArray->JsonArray(v.map(::mask));else->v
            }
            val clean=Json.parseToJsonElement(doc)
            return synchronized(this){
                if(generation!=epoch)throw kotlinx.coroutines.CancellationException("Anonymous search context changed")
                mask(clean).toString()
            }
        }
    }

    internal fun command(bin: File, protocol: String = "bridge-anon-search-v2"): ProcessBuilder {
        require(protocol in setOf("bridge-anon-search-v2", "bridge-public-browse-v1"))
        val builder=ProcessBuilder(bin.absolutePath,protocol).redirectError(ProcessBuilder.Redirect.DISCARD)
        // The native bridge needs no Git, provider, cloud, proxy or other inherited account/environment secrets.
        val env=builder.environment()
        val runtime=if (System.getProperty("os.name").startsWith("Windows",true)) env["SystemRoot"] else null
        env.clear()
        if (runtime!=null) env["SystemRoot"]=runtime
        return builder
    }

    private fun invoke(bin: File, body:ByteArray, protocol: String = "bridge-anon-search-v2"): String? {
        val p=command(bin,protocol).start()
        val pool=Executors.newFixedThreadPool(2){r->Thread(r,"kakalist-anonymous-transport").apply{isDaemon=true}}
        try {
            val write=pool.submit {DataOutputStream(p.outputStream).use { out ->
                out.write(body)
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
