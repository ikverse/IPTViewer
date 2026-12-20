// AndroidNetwork against a small web server on this PC (127.0.0.1, the JDK's own server).
// Made-up logins only.
package app.iptviewer.core.platform

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.zip.GZIPOutputStream
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test

class AndroidNetworkTest {
    private lateinit var server: HttpServer
    private lateinit var base: String
    private val acceptEncodings = CopyOnWriteArrayList<String?>()

    private class FakeOnline(var on: Boolean = true) : OnlineSource {
        val watchers = CopyOnWriteArrayList<(Boolean) -> Unit>()
        override fun online() = on
        override fun watch(changed: (Boolean) -> Unit): () -> Unit {
            watchers += changed
            return { watchers -= changed }
        }
        fun set(v: Boolean) {
            on = v
            watchers.forEach { it(v) }
        }
    }

    private val online = FakeOnline()

    private fun reply(x: HttpExchange, status: Int, body: ByteArray, headers: Map<String, String> = emptyMap(), chunked: Boolean = false) {
        headers.forEach { (k, v) -> x.responseHeaders.add(k, v) }
        x.sendResponseHeaders(status, if (chunked) 0 else if (body.isEmpty()) -1 else body.size.toLong())
        x.responseBody.use { it.write(body) }
    }

    @Before
    fun start() {
        server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        server.executor = Executors.newCachedThreadPool()
        server.createContext("/text") { reply(it, 200, "\uFEFFمرحبا hello ✓".toByteArray()) }
        server.createContext("/status/") { x ->
            val code = x.requestURI.path.substringAfterLast('/').toInt()
            reply(x, code, "nope".toByteArray())
        }
        server.createContext("/slow") { x ->
            try {
                Thread.sleep(3000)
                reply(x, 200, "late".toByteArray())
            } catch (e: Exception) {
                // the client hung up, as it should
            }
        }
        server.createContext("/trickle") { x ->
            // headers at once, then one byte every 300 ms: the whole-request timeout must still end it
            x.sendResponseHeaders(200, 100)
            try {
                repeat(100) {
                    x.responseBody.write('a'.code)
                    x.responseBody.flush()
                    Thread.sleep(300)
                }
                x.responseBody.close()
            } catch (e: Exception) {
                // the client hung up, as it should
            }
        }
        server.createContext("/gzip") { x ->
            acceptEncodings += x.requestHeaders.getFirst("Accept-Encoding")
            val zipped = ByteArrayOutputStream().also { o -> GZIPOutputStream(o).use { it.write(LONG_TEXT.toByteArray()) } }.toByteArray()
            reply(x, 200, zipped, mapOf("Content-Encoding" to "gzip"))
        }
        server.createContext("/big") { x -> reply(x, 200, bigBody(BIG)) }
        server.createContext("/bigchunked") { x -> reply(x, 200, bigBody(BIG), chunked = true) }
        server.createContext("/headers") { x -> reply(x, 200, (x.requestHeaders.getFirst("X-Test") ?: "none").toByteArray()) }
        server.start()
        base = "http://127.0.0.1:${server.address.port}"
    }

    @After
    fun stop() = server.stop(0)

    private fun network(maxBytes: Int = AndroidNetwork.DEFAULT_MAX_BYTES) = AndroidNetwork(online, maxBytes)

    private fun failure(block: suspend () -> Unit): PlatformException = runBlocking {
        try {
            block()
            fail("expected a PlatformException")
            throw AssertionError()
        } catch (e: PlatformException) {
            e
        }
    }

    @Test
    fun text_is_utf8_without_the_bom() = runBlocking {
        assertEquals("مرحبا hello ✓", network().getText("$base/text"))
    }

    @Test
    fun headers_are_sent() = runBlocking {
        assertEquals("yes", network().getText("$base/headers", headers = mapOf("X-Test" to "yes")))
    }

    @Test
    fun error_statuses_give_http_with_the_status() {
        for (code in listOf(401, 404, 500, 503)) {
            val e = failure { network().getText("$base/status/$code") }
            assertEquals(PlatformException.Kind.HTTP, e.kind)
            assertEquals(code, e.status)
            assertTrue(e.message!!.contains("$code"))
        }
    }

    @Test
    fun timeout_before_the_answer() {
        val started = System.nanoTime()
        val e = failure { network().getText("$base/slow", timeoutMs = 500) }
        val ms = (System.nanoTime() - started) / 1_000_000
        assertEquals(PlatformException.Kind.TIMEOUT, e.kind)
        assertTrue("took $ms ms", ms < 2000)
    }

    @Test
    fun timeout_covers_reading_the_answer() {
        val started = System.nanoTime()
        val e = failure { network().getBytes("$base/trickle", timeoutMs = 1000) }
        val ms = (System.nanoTime() - started) / 1_000_000
        assertEquals(PlatformException.Kind.TIMEOUT, e.kind)
        assertTrue("took $ms ms", ms < 2500)
    }

    @Test
    fun gzip_is_asked_for_and_undone() = runBlocking {
        assertEquals(LONG_TEXT, network().getText("$base/gzip"))
        assertEquals("gzip", acceptEncodings.single())
    }

    @Test
    fun a_large_list_arrives_whole() = runBlocking {
        val expected = bigBody(BIG)
        assertArrayEquals(expected, network().getBytes("$base/big"))
        assertArrayEquals(expected, network().getBytes("$base/bigchunked"))
    }

    @Test
    fun too_large_is_refused() {
        val e1 = failure { network(maxBytes = 1024 * 1024).getBytes("$base/big") }
        assertEquals(PlatformException.Kind.OTHER, e1.kind)
        val e2 = failure { network(maxBytes = 1024 * 1024).getBytes("$base/bigchunked") }
        assertEquals(PlatformException.Kind.OTHER, e2.kind)
    }

    @Test
    fun unreachable_server_is_offline() {
        val port = ServerSocket(0).use { it.localPort } // free now, nobody listening
        val e = failure { network().getText("http://127.0.0.1:$port/x") }
        assertEquals(PlatformException.Kind.OFFLINE, e.kind)
        online.on = false
        val e2 = failure { network().getText("http://127.0.0.1:$port/x") }
        assertEquals(PlatformException.Kind.OFFLINE, e2.kind)
        assertEquals("There is no network connection.", e2.message)
    }

    @Test
    fun cancelling_ends_the_request_at_once() = runBlocking {
        val started = System.nanoTime()
        val job = async(Dispatchers.Default, start = CoroutineStart.DEFAULT) { network().getText("$base/slow", timeoutMs = 10_000) }
        Thread.sleep(300)
        job.cancel()
        try {
            job.await()
            fail("should have been cancelled")
        } catch (e: kotlinx.coroutines.CancellationException) {
            // expected
        }
        val ms = (System.nanoTime() - started) / 1_000_000
        assertTrue("took $ms ms", ms < 1500)
    }

    @Test
    fun errors_never_show_the_login() {
        val net = network()
        net.hideInErrors(listOf("madeUpUser", "madeUpPass"))
        val urls = listOf(
            "$base/status/404?username=madeUpUser&password=madeUpPass",
            "$base/status/403/live/madeUpUser/madeUpPass/1.ts",
            "http://madeUpUser:madeUpPass@127.0.0.1:1/x",
            "not a web address madeUpUser madeUpPass",
        )
        for (u in urls) {
            val e = failure { net.getText(u, timeoutMs = 3000) }
            assertFalse(e.message, e.message!!.contains("madeUp"))
            assertFalse(e.message, e.message!!.contains("127.0.0.1"))
        }
    }

    @Test
    fun secrets_are_hidden_in_any_text() {
        val s = Secrets()
        assertEquals(
            "http://h/player_api.php?username=***&password=***&action=get_live_streams",
            s.hide("http://h/player_api.php?username=abc&password=xyz&action=get_live_streams"),
        )
        assertEquals("http://h:8080/movie/***/***/55.m3u8", s.hide("http://h:8080/movie/abc/xyz/55.m3u8"))
        assertEquals("http://h/live/***/***/1.ts", s.hide("http://h/live/abc/xyz/1.ts"))
        s.add(listOf("secretWord", ""))
        assertEquals("a *** b", s.hide("a secretWord b"))
    }

    @Test
    fun online_state_and_its_listener() {
        val net = network()
        assertTrue(net.online())
        val heard = CopyOnWriteArrayList<Boolean>()
        val stop = net.onOnlineChange { heard += it }
        online.set(false)
        assertFalse(net.online())
        online.set(true)
        stop()
        online.set(false)
        assertEquals(listOf(false, true), heard.toList())
        assertTrue("stops watching the system when nobody listens", online.watchers.isEmpty())
    }

    private companion object {
        const val BIG = 40 * 1024 * 1024 + 123
        val LONG_TEXT = "Arabic عربي and English, again and again. ".repeat(5000)

        fun bigBody(size: Int) = ByteArray(size) { (it * 31 + 7).toByte() }
    }
}
