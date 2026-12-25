// Missing years, countries, languages and genres, looked up by name on Wikidata, and IMDb's
// ratings, in the background, as the PC and the TVs do it (samsung/app/details.ts): the brain
// says what to ask, reads the answers and fills the catalogue in when it is loaded or
// refreshed, so the screens never change while they are being used; this asks and saves.
//
// 100 titles a question, one question at a time, 5 seconds apart, saved after each one (per
// provider, an app-wide value). Nothing is asked while a stream plays or there is no
// connection; after a failure it waits 10 minutes. IMDb's ratings file is read in small pieces
// and never kept, once every title was asked about and then once a week.
package app.iptviewer.services

import app.iptviewer.core.Brain
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.Network
import app.iptviewer.core.platform.Storage
import java.net.URLEncoder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

class Details(
    private val brain: Brain,
    private val network: Network,
    private val storage: Storage,
    /** true while a stream plays: no questions then */
    private val busy: () -> Boolean,
    /** the open provider's id */
    private val current: () -> String?,
    /** the open provider's catalogue (another one after each refresh), null when there is none */
    private val catalogue: () -> Any?,
) {
    /** the catalogue everything was asked about */
    private var done: Any? = null

    /** What one turn did. */
    enum class Turn { ASKED, FINISHED, NOTHING, FAILED }

    /** Give the brain what was looked up for [id], before its catalogue is loaded. */
    suspend fun load(id: String) {
        val text = runCatching { storage.loadApp(KEY_PREFIX + id) }.getOrNull()
        runCatching { brain.loadDetails(text) }
    }

    /** Runs for as long as the app does. */
    suspend fun run() {
        while (true) {
            delay(PAUSE_MS)
            if (turn() == Turn.FAILED) delay(RETRY_MS)
        }
    }

    /** One question, or the ratings when no question is left. Public for the tests. */
    suspend fun turn(): Turn {
        val id = current() ?: return Turn.NOTHING
        val cat = catalogue() ?: return Turn.NOTHING
        if (cat === done || busy() || !network.online()) return Turn.NOTHING
        return try {
            val q = brain.detailsNext(nowSeconds())
            when {
                id != current() -> Turn.NOTHING
                q != null -> ask(id, q.url, q.query)
                ratings(id) -> Turn.FINISHED.also { done = cat }
                else -> Turn.NOTHING
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Turn.FAILED
        }
    }

    private suspend fun ask(id: String, url: String, query: String): Turn {
        val a = network.send("POST", url, "query=" + URLEncoder.encode(query, "UTF-8"), ASK_MS, HEADERS)
        if (id != current()) return Turn.NOTHING
        if (a.status != 200 || !brain.detailsFromAnswer(a.body, nowSeconds())) return if (id == current()) Turn.FAILED else Turn.NOTHING
        save(id)
        return Turn.ASKED
    }

    /** Reads IMDb's file when it is due. False when a stream started: again after it. */
    private suspend fun ratings(id: String): Boolean {
        val url = brain.ratingsWanted(nowSeconds()) ?: return true
        val file = network.getBytes(url, RATINGS_MS)
        for (i in file.indices step PIECE) {
            if (busy() || id != current()) return false
            brain.readRatings(file.copyOfRange(i, minOf(i + PIECE, file.size)))
        }
        if (id != current()) return false
        brain.endRatings(nowSeconds())
        save(id)
        return true
    }

    private suspend fun save(id: String) {
        val text = brain.detailsText()
        if (id == current()) runCatching { storage.saveApp(KEY_PREFIX + id, text) }
    }

    /** A provider was removed: what was looked up for it goes too. */
    suspend fun forget(id: String) {
        runCatching { storage.removeApp(KEY_PREFIX + id) }
    }

    companion object {
        const val PAUSE_MS = 5_000L
        const val RETRY_MS = 600_000L
        const val ASK_MS = 70_000L
        const val RATINGS_MS = 180_000L

        /** A piece of the ratings file: a few milliseconds of the brain's time. */
        const val PIECE = 65_536
        const val KEY_PREFIX = "details."
        private val HEADERS = mapOf("Content-Type" to "application/x-www-form-urlencoded", "Accept" to "application/sparql-results+json")
    }
}
