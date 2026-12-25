// Missing years, countries, languages and genres, and IMDb's ratings, in the background, as the
// PC does it (pc/crates/app/src/details.rs). Two files with the details of every movie and series
// known to free sources are packed inside the app (assets, [Titles]) and looked through by the
// brain. Only about titles the provider added after they were made are Wikidata and TVmaze asked,
// by name. IMDb's ratings file is downloaded from IMDb and kept for a few days.
//
// What was found is kept once for all providers (an app-wide value). Nothing is read, asked or
// downloaded while a stream plays or without a connection; after a failure it waits 10 minutes,
// then longer.
package app.iptviewer.services

import app.iptviewer.core.Brain
import app.iptviewer.core.DetailsQuestion
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.Storage
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.URLEncoder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.withContext

/** The packed title database: opens "files.json", "wikidata" or "tvmaze". */
typealias Titles = (name: String) -> InputStream

class Details(
    private val brain: Brain,
    private val network: Network,
    private val storage: Storage,
    /** null: nothing is looked up */
    private val titles: Titles?,
    /** where IMDb's file is kept */
    private val dir: File,
    /** true while a stream plays */
    private val playing: () -> Boolean,
    /** the open provider's catalogue (another one after each refresh), null when there is none */
    private val catalogue: () -> Any?,
    /** something new is known about the open catalogue's titles */
    private val found: () -> Unit,
) {
    private var loaded = false
    private var list: String? = null
    private var doing = ""
    private val versions = MutableStateFlow(0)

    /** Goes up when [lines] changed. */
    val version: StateFlow<Int> get() = versions

    /** What one turn did. */
    enum class Turn { NOTHING, READ, FAILED }

    /** Give the brain what was looked up on this device: once, before the first catalogue. */
    suspend fun load() {
        if (loaded) return
        loaded = true
        val text = runCatching { storage.loadApp(KEY) }.getOrNull()
        runCatching { brain.loadDetails(text) }
    }

    /** Settings › About: the words for the details and for the ratings. */
    suspend fun lines(): List<String> = if (catalogue() == null) emptyList() else runCatching { brain.detailsLines(doing) }.getOrDefault(emptyList())

    private fun set(what: String) {
        doing = what
        versions.value++
    }

    /** Runs for as long as the app does. */
    suspend fun run() {
        var retry = RETRY_MS
        var next = 0L
        var seen: Any? = null
        if (titles == null) return
        while (true) {
            delay(1_000)
            val cat = catalogue() ?: continue
            if (cat !== seen) {
                seen = cat
                next = clock() + FIRST_MS
            }
            if (clock() < next || busy()) continue
            when (turn()) {
                Turn.FAILED -> {
                    next = clock() + retry
                    retry = minOf(retry * 2, RETRY_MOST_MS)
                }
                // more may be due at once: the questions come after the first look through the files
                Turn.READ -> retry = RETRY_MS
                Turn.NOTHING -> if (!busy()) next = clock() + LOOK_AGAIN_MS
            }
        }
    }

    private fun clock() = System.nanoTime() / 1_000_000
    private fun busy() = playing() || !network.online()

    /** Reads what is due. Public for the tests. */
    suspend fun turn(): Turn {
        if (titles == null || catalogue() == null || busy()) return Turn.NOTHING
        return try {
            val list = list ?: withContext(Dispatchers.IO) { titles.invoke("files.json").use { it.readBytes().decodeToString() } }.also { list = it }
            if (!brain.detailsDue(list, nowSeconds(), false)) return Turn.NOTHING
            set("reading")
            val plan = brain.detailsBegin(list, nowSeconds(), false)
            for (name in plan.files) read(name, withContext(Dispatchers.IO) { titles.invoke(name) })
            while (true) {
                val q = brain.detailsQuestion() ?: break
                delay(q.pause * 1_000L)
                while (busy()) delay(1_000)
                brain.detailsAnswer(ask(q))
            }
            plan.ratings?.let {
                try {
                    ratings(it)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    // the details are taken in without the ratings, which are tried again
                }
            }
            val changed = brain.detailsEnd(nowSeconds())
            val text = brain.detailsText()
            runCatching { storage.saveApp(KEY, text) }
            set("")
            if (changed) found()
            Turn.READ
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            runCatching { brain.detailsStop() }
            set("failed")
            Turn.FAILED
        }
    }

    /** The answer's text; null when the service could not be reached. */
    private suspend fun ask(q: DetailsQuestion): String? = try {
        when (val query = q.query) {
            null -> network.getText(q.url, ASK_MS)
            else -> network.send("POST", q.url, "query=" + URLEncoder.encode(query, "UTF-8"), ASK_MS, ASK_HEADERS).let { if (it.status == 200) it.body else null }
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }

    /** IMDb's file, kept for a few days. */
    private suspend fun ratings(url: String) {
        val file = File(dir, "ratings.gz")
        val kept = withContext(Dispatchers.IO) { file.isFile && System.currentTimeMillis() - file.lastModified() in 0 until RATINGS_KEPT_MS }
        if (!kept) {
            val bytes = download(url)
            withContext(Dispatchers.IO) {
                dir.mkdirs()
                val part = File(dir, "ratings.part")
                part.writeBytes(bytes)
                file.delete()
                if (!part.renameTo(file)) throw IOException("could not keep the file")
            }
        }
        try {
            read("ratings", withContext(Dispatchers.IO) { file.inputStream() })
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            withContext(Dispatchers.IO) { file.delete() }
            throw e
        }
    }

    private suspend fun read(name: String, input: InputStream) = input.use {
        brain.detailsOpen(name)
        val piece = ByteArray(PIECE)
        while (true) {
            while (playing()) delay(1_000)
            val n = withContext(Dispatchers.IO) { it.read(piece) }
            if (n < 0) break
            brain.readPiece(piece.copyOf(n))
        }
        brain.detailsClose()
    }

    /** A stream that starts meanwhile has the line to itself: the download begins again after it. */
    private suspend fun download(url: String): ByteArray {
        while (true) {
            while (busy()) delay(1_000)
            val got = supervisorScope {
                val body = async { network.getBytes(url, FILE_MS) }
                var stopped = false
                val watch = launch {
                    while (!playing()) delay(500)
                    stopped = true
                    body.cancel()
                }
                try {
                    body.await()
                } catch (e: Exception) {
                    currentCoroutineContext().ensureActive()
                    if (stopped) null else throw e
                } finally {
                    watch.cancel()
                }
            }
            if (got != null) return got
        }
    }

    companion object {
        /** After the app opened or a catalogue arrived: Home first. */
        const val FIRST_MS = 5_000L
        const val RETRY_MS = 600_000L
        const val RETRY_MOST_MS = 6 * 3_600_000L
        const val LOOK_AGAIN_MS = 3_600_000L
        const val ASK_MS = 90_000L
        private val ASK_HEADERS = mapOf("Content-Type" to "application/x-www-form-urlencoded", "Accept" to "application/sparql-results+json")

        /** a slow line may need long for IMDb's file */
        const val FILE_MS = 1_800_000L
        const val RATINGS_KEPT_MS = 3 * 86_400_000L

        /** A piece of a file: a few milliseconds of the brain's time. */
        const val PIECE = 65_536
        const val KEY = "details"
    }
}
