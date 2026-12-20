// Posters for titles the provider sends none for, as the Samsung app finds them
// (samsung/app/posters.ts): the brain names the questions (TVmaze, then Wikipedia, no keys) and
// reads each answer; this asks them one at a time, at least half a second apart per service,
// and keeps a picture only from the hosts the brain allows. Nothing is asked while a stream
// plays or the phone has no connection. A title with no picture anywhere keeps its colour tile.
//
// Found posters are kept per provider on disk (an app-wide value), under the title's kind and
// name as well as its id: an id can change at the next sync; a name does not.
package app.iptviewer.services

import app.iptviewer.core.Brain
import app.iptviewer.core.Id
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.Storage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

class Posters(
    private val brain: Brain,
    private val network: Network,
    private val storage: Storage,
    private val scope: CoroutineScope,
    /** true while a stream plays: no questions then */
    private val busy: () -> Boolean,
    private val gapMs: Long = GAP_MS,
) {
    private val found = MutableStateFlow<Map<Id, String>>(emptyMap())
    val byId: StateFlow<Map<Id, String>> = found

    /** the open provider's found pictures by "kind|title" */
    private var byKey = HashMap<String, String>()

    /** asked since the catalogue was loaded (found or not) */
    private val seen = HashSet<Id>()
    private val queue = ArrayDeque<Id>()
    private val lock = Mutex()
    private val wake = Channel<Unit>(Channel.CONFLATED)

    @Volatile
    private var working = false
    private var saver: Job? = null
    private val lastAsk = HashMap<String, Long>()

    @Volatile
    private var provider: String? = null

    /** Every service question in order, for the tests: the service ("tvmaze", "wikipedia-en" …), the title, the time. */
    val asked = mutableListOf<Triple<String, Id, Long>>()

    /** Follow the open provider (or a new catalogue: ids may have changed). */
    suspend fun open(p: String?) {
        lock.withLock {
            provider = p
            byKey = HashMap()
            seen.clear()
            queue.clear()
            found.value = emptyMap()
        }
        if (p == null) return
        val text = runCatching { storage.loadApp(KEY_PREFIX + p) }.getOrNull() ?: return
        val o = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: return
        lock.withLock {
            if (provider != p) return
            for ((k, v) in o) (v as? JsonPrimitive)?.contentOrNull?.let { byKey[k] = it }
        }
    }

    /** A new catalogue: titles are asked again (most answers come from the saved list). */
    suspend fun catalogueChanged() = lock.withLock {
        seen.clear()
        queue.clear()
        found.value = emptyMap()
    }

    /** A title shown without a poster: look for one. */
    fun want(id: Id) {
        scope.launch {
            lock.withLock {
                if (provider == null || !seen.add(id)) return@launch
                queue.addLast(id)
                if (queue.size > QUEUE_MAX) queue.removeFirst()
            }
            wake.trySend(Unit)
        }
    }

    /** One worker for the provider's whole life: woken when a title joins the queue. */
    private val worker: Job = scope.launch {
        for (x in wake) {
            while (true) {
                val id = lock.withLock { queue.removeLastOrNull().also { working = it != null } } ?: break // the newest: the tiles in view now
                while (busy() || !network.online()) delay(5_000)
                val p = provider
                val url = runCatching { find(id) }.getOrNull()
                if (url != null && p == provider) found.value = found.value + (id to url)
            }
        }
    }

    /** Has a poster been found (or a frame kept) for [id]? */
    fun has(id: Id) = found.value.containsKey(id)

    /**
     * A frame of the stream kept as [id]'s poster: used when the services find none, and shown
     * at once if nothing was found yet. Kept with the found posters, under "frame|kind|title".
     */
    suspend fun keepFrame(id: Id, address: String) {
        val d = runCatching { brain.detail(id) }.getOrNull() ?: return
        lock.withLock { byKey[FRAME + "${d.kind.name.lowercase()}|${d.title}"] = address }
        saveSoon()
        if (!found.value.containsKey(id)) found.value = found.value + (id to address)
    }

    private suspend fun find(id: Id): String? {
        val d = runCatching { brain.detail(id) }.getOrNull() ?: return null
        val key = "${d.kind.name.lowercase()}|${d.title}"
        lock.withLock { byKey[key] }?.let { return it }
        val frame = lock.withLock { byKey[FRAME + key] }
        val how = brain.posterLookup(id) ?: return frame
        for (step in how.steps) {
            wait(step.service, id)
            val text = try {
                network.getText(step.url, ASK_MS)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                continue
            }
            val url = runCatching { brain.posterFromAnswer(id, step.service, text) }.getOrNull()
            if (url != null && how.pictureHosts.any { url.startsWith(it) }) {
                lock.withLock { byKey[key] = url }
                saveSoon()
                return url
            }
        }
        return frame
    }

    /** At least [gapMs] between two questions to one service. */
    private suspend fun wait(service: String, id: Id) {
        val since = System.currentTimeMillis() - (lastAsk[service] ?: 0L)
        if (since < gapMs) delay(gapMs - since)
        val now = System.currentTimeMillis()
        lastAsk[service] = now
        synchronized(asked) { asked += Triple(service, id, now) }
    }

    private fun saveSoon() {
        saver?.cancel()
        val p = provider ?: return
        saver = scope.launch {
            delay(SAVE_AFTER_MS)
            val text = lock.withLock {
                if (provider != p) return@launch
                buildJsonObject { for ((k, v) in byKey) put(k, v) }.toString()
            }
            runCatching { storage.saveApp(KEY_PREFIX + p, text) }
        }
    }

    /** A provider was removed: its posters go too. */
    suspend fun forget(p: String) {
        runCatching { storage.removeApp(KEY_PREFIX + p) }
    }

    /** Write what is waiting now (tests, and before the app ends). */
    suspend fun flush() {
        saver?.cancel()
        val p = provider ?: return
        val text = lock.withLock { buildJsonObject { for ((k, v) in byKey) put(k, v) }.toString() }
        runCatching { storage.saveApp(KEY_PREFIX + p, text) }
    }

    /** Waits until nothing is left to ask (tests). */
    suspend fun idle() {
        while (working || lock.withLock { queue.isNotEmpty() }) delay(20)
    }

    companion object {
        const val GAP_MS = 500L
        const val FRAME = "frame|"
        const val ASK_MS = 10_000L
        const val QUEUE_MAX = 120
        const val SAVE_AFTER_MS = 3_000L
        const val KEY_PREFIX = "posters."
    }
}
