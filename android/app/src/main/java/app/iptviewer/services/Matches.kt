// Live TV › Matches (docs/matches.md), as the PC fetches it: beIN's football schedule and the
// team logos, downloaded in the background. The brain says what is due and reads each answer
// (what is kept, Egypt time, linking to the provider's channels, logo names); this only fetches.
//
// - The schedule: once the catalogue is ready, every 3 hours (10 minutes after a failure), and
//   at once from Settings › Matches, the refresh button or Try again. Nothing while a stream
//   plays, offline, or with Settings › Matches off.
// - Logos: one lookup at a time (TheSportsDB at most every 2 seconds, a 10-minute pause when a
//   service refuses or cannot be reached), one picture at a time, kept in files/iptviewer/teams.
// - The saved schedule is an app-wide value ("matches"), the same for every provider.
package app.iptviewer.services

import app.iptviewer.core.Brain
import app.iptviewer.core.nowSeconds
import app.iptviewer.core.platform.Network
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

const val MATCHES_KEY = "matches"

class Matches(
    private val brain: Brain,
    private val network: Network,
    private val scope: CoroutineScope,
    filesRoot: File,
    /** true while a stream plays: nothing starts then */
    private val busy: () -> Boolean,
    /** Settings › Matches is on */
    private val on: suspend () -> Boolean,
    /** a provider's catalogue is open (the schedule asks for its beIN channels) */
    private val ready: () -> Boolean,
    private val days: Int = 7,
    private val tsdbGapMs: Long = 2_000,
) {
    private val dir = File(filesRoot, "teams").apply { mkdirs() }
    private val changes = MutableStateFlow(0)
    val version: StateFlow<Int> = changes
    private val lock = Mutex()
    private var lookups: Job? = null
    private var pauseUntil = 0L
    private val pictures = Mutex()
    private val asked = java.util.Collections.synchronizedSet(HashSet<String>())

    /** Downloads what is due; [force]: the schedule now. Returns true when something was read. */
    suspend fun run(force: Boolean): Boolean = lock.withLock {
        if (!ready() || busy() || !network.online() || !on()) return false
        val now = nowSeconds()
        var due = runCatching { brain.matchesDue(now, days, force) }.getOrNull() ?: return false
        var read = false
        due.channels?.let { url ->
            brain.matchesFromAnswer("channels", get(url, due.userAgent), now)
            read = true
            due = runCatching { brain.matchesDue(now, days, true) }.getOrNull() ?: return read
        }
        due.schedule?.let { url ->
            brain.matchesFromAnswer("schedule", get(url, due.userAgent), nowSeconds())
            read = true
        }
        if (read) changes.value++
        read
    }

    private suspend fun get(url: String, agent: String): String? = try {
        network.getText(url, LIST_MS, if (agent.isEmpty()) emptyMap() else mapOf("User-Agent" to agent))
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    /** Matches is drawn with this filter: look up the logos its cards still lack, one at a time. */
    fun shown(filter: String) {
        lookups?.cancel()
        lookups = scope.launch {
            val steps = runCatching { brain.logoSteps(filter, nowSeconds(), days, 40) }.getOrDefault(emptyList())
            for (s in steps) {
                while (busy() || !network.online() || nowSeconds() < pauseUntil) delay(5_000)
                if (!on()) return@launch
                if (s.service == "tsdb") delay(tsdbGapMs)
                val text = runCatching { network.getText(s.url, ASK_MS) }.getOrNull()
                if (text == null) {
                    // refused or unreachable: wait 10 minutes, then go on from here
                    pauseUntil = nowSeconds() + 600
                    continue
                }
                if (runCatching { brain.logoFromAnswer(s, text, nowSeconds()) }.getOrDefault(0) > 0) changes.value++
            }
        }
    }

    /** A team logo as a file address once kept; until then null (asked for here, once). */
    fun logo(url: String): String? {
        val f = fileOf(url)
        if (f.isFile) return f.toURI().toString()
        if (asked.add(url)) scope.launch { fetch(url, f) }
        return null
    }

    private suspend fun fetch(url: String, f: File) = pictures.withLock {
        val bytes = runCatching { network.getBytes(url, ASK_MS) }.getOrNull()
        if (bytes == null || bytes.isEmpty()) {
            asked.remove(url)
            return@withLock
        }
        val tmp = File(f.path + ".part")
        if (runCatching { tmp.writeBytes(bytes); tmp.renameTo(f) }.getOrDefault(false)) changes.value++
    }

    private fun fileOf(url: String) = File(dir, "%016x.img".format(fnv(url)))

    companion object {
        private const val LIST_MS = 60_000L
        private const val ASK_MS = 15_000L

        /** FNV-1a: a short, stable file name for an address (as the PC names its files). */
        fun fnv(s: String): Long {
            var h = -0x340d631b7bdddcdbL
            for (b in s.encodeToByteArray()) {
                h = h xor (b.toLong() and 0xff)
                h *= 0x100000001b3L
            }
            return h
        }
    }

    /** For the tests: the step list of the last [shown] has been worked through. */
    suspend fun idle() {
        lookups?.join()
        pictures.withLock { }
    }
}
