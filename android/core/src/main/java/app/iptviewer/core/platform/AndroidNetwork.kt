// The real Network: GET requests over the system's HttpURLConnection (plain http allowed; the
// app's manifest permits clear text), gzip, a size limit, a timeout that covers the whole
// request, the contract's error kinds with the HTTP status, and the online state from the
// system's connectivity service. Make one with an Android Context:
//
//     val network = AndroidNetwork(context)
//
// No error text ever contains the address (it holds the login); every text also goes
// through [Secrets.hide] for the words given to [hideInErrors]. Nothing here logs.
package app.iptviewer.core.platform

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network as SystemNetwork
import android.net.NetworkCapabilities
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URL
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.zip.GZIPInputStream
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.suspendCancellableCoroutine

/** Where the online state comes from: the connectivity service on the phone, a stand-in in tests. */
interface OnlineSource {
    fun online(): Boolean

    /** Starts telling [changed] about changes (only real changes); returns how to stop. */
    fun watch(changed: (Boolean) -> Unit): () -> Unit
}

class AndroidNetwork internal constructor(
    private val onlineSource: OnlineSource,
    /** The largest answer read, in bytes. The provider's lists are tens of megabytes. */
    private val maxBytes: Int = DEFAULT_MAX_BYTES,
) : Network {
    constructor(context: Context) : this(ConnectivityOnline(context.applicationContext))

    private val secrets = Secrets()
    private val listeners = CopyOnWriteArrayList<(Boolean) -> Unit>()
    private var stopWatching: (() -> Unit)? = null

    override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>): String =
        getText(url, timeoutMs, headers) { }

    override suspend fun getText(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit): String {
        val bytes = get(url, timeoutMs, headers, onBytes)
        // a BOM at the start is not part of the text
        val skip = if (bytes.size >= 3 && bytes[0] == 0xEF.toByte() && bytes[1] == 0xBB.toByte() && bytes[2] == 0xBF.toByte()) 3 else 0
        return String(bytes, skip, bytes.size - skip, Charsets.UTF_8)
    }

    override suspend fun getBytes(url: String, timeoutMs: Long, headers: Map<String, String>): ByteArray =
        get(url, timeoutMs, headers)

    override suspend fun send(method: String, url: String, body: String, timeoutMs: Long, headers: Map<String, String>): SendAnswer {
        var status = 0
        val bytes = get(url, timeoutMs, headers, send = Outgoing(method, body.encodeToByteArray()) { status = it })
        return SendAnswer(status, String(bytes, Charsets.UTF_8))
    }

    /** A request with a body: its method and bytes, and where its status goes (any status is an answer). */
    private class Outgoing(val method: String, val body: ByteArray, val status: (Int) -> Unit)

    override fun hideInErrors(secrets: List<String>) = this.secrets.add(secrets)

    override fun online(): Boolean = onlineSource.online()

    @Synchronized
    override fun onOnlineChange(listener: (Boolean) -> Unit): Unsubscribe {
        listeners += listener
        if (stopWatching == null) stopWatching = onlineSource.watch { on -> for (l in listeners) l(on) }
        return {
            synchronized(this) {
                listeners -= listener
                if (listeners.isEmpty()) {
                    stopWatching?.invoke()
                    stopWatching = null
                }
            }
        }
    }

    private fun fail(kind: PlatformException.Kind, message: String, status: Int? = null) =
        PlatformException(kind, secrets.hide(message), status)

    /**
     * One GET, on a background thread. Cancelling the coroutine or running out of time
     * disconnects the request at once, even in the middle of reading the answer.
     */
    private suspend fun get(url: String, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit = {}, send: Outgoing? = null): ByteArray {
        val connection = try {
            URL(url).openConnection() as HttpURLConnection
        } catch (e: Exception) {
            throw fail(PlatformException.Kind.OTHER, "The address is not a web address.")
        }
        val timedOut = AtomicBoolean(false)
        val cancelled = AtomicBoolean(false)
        val settled = AtomicBoolean(false)
        val timeoutText = "No answer from the server within ${(timeoutMs + 999) / 1000} seconds."
        return suspendCancellableCoroutine { cont ->
            // the first of: the answer, the timeout, a cancel; the others are ignored
            fun settle(result: Result<ByteArray>) {
                if (settled.compareAndSet(false, true) && cont.isActive) {
                    result.fold({ cont.resume(it) }, { cont.resumeWithException(it) })
                }
            }
            val timer = TIMER.schedule({
                timedOut.set(true)
                // the call ends now even if a read is still blocked (Java on the PC does not
                // stop a running read on disconnect; Android's does)
                settle(Result.failure(fail(PlatformException.Kind.TIMEOUT, timeoutText)))
                connection.disconnect()
            }, timeoutMs, TimeUnit.MILLISECONDS)
            cont.invokeOnCancellation {
                cancelled.set(true)
                connection.disconnect()
            }
            WORKERS.execute {
                val result = try {
                    Result.success(fetch(connection, timeoutMs, headers, onBytes, send))
                } catch (e: PlatformException) {
                    Result.failure(e)
                } catch (e: Throwable) {
                    Result.failure(
                        when {
                            timedOut.get() || e is SocketTimeoutException -> fail(PlatformException.Kind.TIMEOUT, timeoutText)
                            cancelled.get() -> fail(PlatformException.Kind.ABORTED, "The request was cancelled.")
                            e is OutOfMemoryError -> fail(PlatformException.Kind.OTHER, "The answer is too large for this phone.")
                            e is IOException && !onlineSource.online() ->
                                fail(PlatformException.Kind.OFFLINE, "There is no network connection.")
                            else -> fail(PlatformException.Kind.OFFLINE, "Could not reach the server. Check the internet connection.")
                        },
                    )
                } finally {
                    timer.cancel(false)
                    connection.disconnect()
                }
                // after a cancel the coroutine has already ended with CancellationException
                settle(result)
            }
        }
    }

    private fun fetch(c: HttpURLConnection, timeoutMs: Long, headers: Map<String, String>, onBytes: (Long) -> Unit, send: Outgoing? = null): ByteArray {
        val t = timeoutMs.coerceIn(1, Int.MAX_VALUE.toLong()).toInt()
        c.connectTimeout = t
        c.readTimeout = t
        c.instanceFollowRedirects = true
        c.useCaches = false
        // HttpURLConnection knows no PATCH: it goes as a POST that says it is one
        val method = send?.method?.uppercase() ?: "GET"
        c.requestMethod = if (method == "PATCH") "POST" else method
        if (method == "PATCH") c.setRequestProperty("X-HTTP-Method-Override", "PATCH")
        for ((k, v) in headers) c.setRequestProperty(k, v)
        // asked for here, so it is undone here, the same on the phone and the PC
        if (headers.keys.none { it.equals("Accept-Encoding", ignoreCase = true) }) c.setRequestProperty("Accept-Encoding", "gzip")
        if (send != null && method != "GET") {
            c.doOutput = true
            c.setFixedLengthStreamingMode(send.body.size)
            c.outputStream.use { it.write(send.body) }
        }
        val status = c.responseCode
        send?.status?.invoke(status)
        if (status !in 200..299 && send == null) {
            throw fail(PlatformException.Kind.HTTP, "The server answered with error $status.", status)
        }
        val gzip = c.contentEncoding?.trim()?.equals("gzip", ignoreCase = true) == true
        val declared = c.getHeaderField("Content-Length")?.trim()?.toLongOrNull()
        if (!gzip && declared != null && declared > maxBytes) throw tooLarge()
        val raw = (if (status in 200..299) c.inputStream else c.errorStream) ?: return ByteArray(0)
        val input = if (gzip) GZIPInputStream(raw, 64 * 1024) else raw
        return input.use { readAll(it, if (gzip) null else declared, onBytes) }
    }

    private fun tooLarge() = fail(PlatformException.Kind.OTHER, "The answer is larger than ${maxBytes / (1024 * 1024)} MB.")

    /**
     * Reads the whole answer. When its length is known the bytes go straight into one array
     * of that size, so a list of tens of megabytes is never held twice; otherwise the array
     * grows by half each time and is trimmed once at the end. [onBytes] hears how much has
     * come, every quarter of a megabyte.
     */
    private fun readAll(input: InputStream, knownLength: Long?, onBytes: (Long) -> Unit): ByteArray {
        var buf = ByteArray(if (knownLength != null && knownLength >= 0) knownLength.toInt() else 256 * 1024)
        var n = 0
        var told = 0
        while (true) {
            if (n - told >= 256 * 1024) {
                told = n
                onBytes(n.toLong())
            }
            if (n == buf.size) {
                if (knownLength != null && n.toLong() == knownLength) {
                    // the promised length is read: anything more is a broken answer
                    if (input.read() == -1) return buf
                }
                if (buf.size >= maxBytes) throw tooLarge()
                val next = minOf(maxBytes.toLong(), maxOf(buf.size + buf.size / 2L, buf.size + 64 * 1024L)).toInt()
                buf = buf.copyOf(next)
            }
            val r = input.read(buf, n, buf.size - n)
            if (r == -1) break
            n += r
            if (n > maxBytes) throw tooLarge()
        }
        return if (n == buf.size) buf else buf.copyOf(n)
    }

    companion object {
        /** 200 MB: the largest provider list seen is a few tens of megabytes. */
        const val DEFAULT_MAX_BYTES = 200 * 1024 * 1024

        private val WORKERS = Dispatchers.IO.asExecutor()
        private val TIMER: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
            Thread(r, "iptviewer-network-timer").apply { isDaemon = true }
        }
    }
}

/** The online state from the system's connectivity service (needs ACCESS_NETWORK_STATE). */
internal class ConnectivityOnline(context: Context) : OnlineSource {
    private val cm = context.getSystemService(ConnectivityManager::class.java)

    override fun online(): Boolean {
        val net = cm?.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(net) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    override fun watch(changed: (Boolean) -> Unit): () -> Unit {
        val manager = cm ?: return {}
        var last = online()
        val callback = object : ConnectivityManager.NetworkCallback() {
            private fun check() {
                val now = online()
                if (now != last) {
                    last = now
                    changed(now)
                }
            }

            override fun onAvailable(network: SystemNetwork) = check()
            override fun onLost(network: SystemNetwork) = check()
            override fun onCapabilitiesChanged(network: SystemNetwork, caps: NetworkCapabilities) = check()
        }
        try {
            manager.registerDefaultNetworkCallback(callback)
        } catch (e: RuntimeException) {
            return {} // too many callbacks or no permission: the state can still be asked with online()
        }
        return { runCatching { manager.unregisterNetworkCallback(callback) } }
    }
}
