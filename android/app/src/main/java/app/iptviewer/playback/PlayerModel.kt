// The player screen's logic, as samsung/ui/screens/player.ts and samsung/app/player.ts have it:
// opens what was asked for through Services, follows the Player's events, saves the position
// through the brain (on pause, on leaving, every 10 s), offers Skip from the brain's skipOffer,
// marks intros and outros, zaps channels, moves to the next episode.
package app.iptviewer.playback

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.iptviewer.AppState
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.EpisodeRow
import app.iptviewer.core.SettingKeys
import app.iptviewer.core.SkipOffer
import app.iptviewer.core.nowSeconds
import app.iptviewer.services.PlayInfo
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.player.EndReason
import app.iptviewer.player.MediaButton
import app.iptviewer.player.PlayerEvent
import app.iptviewer.player.PlayerException
import app.iptviewer.player.Track
import app.iptviewer.player.TrackKind
import app.iptviewer.player.Unsubscribe
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * When to take a frame as the poster of a title that has none, as the PC does: about 10% in
 * (the last second of a very short video), never for a live channel, and only once the video
 * has played 3 s since it opened, so the picture is not a black one from the start.
 */
object FramePoster {
    const val PLAYED_S = 3.0

    fun due(pos: Double, len: Double, live: Boolean, played: Double): Boolean =
        !live && len > 1 && played >= PLAYED_S && pos >= minOf(len * 0.1, len - 1)
}

/** What the end of a video does: a movie or episode stays at its end, paused; a live channel has no end. */
object EndRule {
    fun staysAtEnd(live: Boolean) = !live
}

/** As many channels as a list can have (the player's channel lists ask for all of them). */
const val ALL_CHANNELS = 100_000

/** Where the player is, saved this often while playing (and on pause and on leaving). */
const val SAVE_EVERY_MS = 5_000L

/** "1:02:03" or "26:34". */
fun clock(seconds: Double): String {
    val t = seconds.coerceAtLeast(0.0).toLong()
    val h = t / 3600
    val m = (t % 3600) / 60
    val s = t % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** The player's side panels. Back in TRACKS returns to SETTINGS; elsewhere it closes the panel. */
enum class Panel { CHANNELS, EPISODES, QUALITY, SETTINGS, TRACKS }

/** One entry of the Episodes panel: a season heading or an episode. */
sealed interface EpisodeLine {
    data class Head(val title: String) : EpisodeLine
    data class Ep(val row: EpisodeRow, val playing: Boolean) : EpisodeLine
}

@Stable
class PlayerModel(private val app: AppState, private val scope: CoroutineScope) {
    private val player get() = app.services.player
    private val brain get() = app.brain

    var info by mutableStateOf<PlayInfo?>(null)
        private set
    var pos by mutableDoubleStateOf(0.0)
        private set
    var len by mutableDoubleStateOf(0.0)
        private set
    var paused by mutableStateOf(false)
        private set
    var buffering by mutableStateOf(true)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    /** why it failed, in the player's plain words ("" when it gave none); never an address */
    var why by mutableStateOf("")
        private set
    var subtitle by mutableStateOf("")
        private set
    var offer by mutableStateOf<SkipOffer?>(null)
        private set
    var audio by mutableStateOf<List<Track>>(emptyList())
        private set
    var subs by mutableStateOf<List<Track>>(emptyList())
        private set

    /** the controls are on screen */
    var controls by mutableStateOf(true)
        private set

    /** bumped by every touch or key, so the 4 s hiding clock starts again */
    var touched by mutableLongStateOf(0L)
        private set

    var panel by mutableStateOf<Panel?>(null)
        private set
    var channels by mutableStateOf<List<ChannelRow>>(emptyList())
        private set
    var episodes by mutableStateOf<List<EpisodeLine>>(emptyList())
        private set
    var hasMarks by mutableStateOf(false)
        private set

    /** goes up at each play or pause: the big sign in the middle shows for a moment */
    var flash by mutableIntStateOf(0)
        private set

    /** where an intro mark started (seconds), while waiting for its end */
    var markStart by mutableStateOf<Double?>(null)
        private set

    private var autoSkip = false
    private var unsubscribe: Unsubscribe? = null
    private var saver: Job? = null
    private var offerAsk = 0
    private var zapList: List<String> = emptyList()
    private var openedAt = 0L
    private var frameTried = false

    val live: Boolean get() = info?.live == true

    // ------------------------------------------------------------------ starting and leaving

    fun attach() {
        if (unsubscribe != null) return
        unsubscribe = player.on(::onEvent)
    }

    /** Plays a request (the first one, another channel, the next episode, another version). */
    fun start(request: PlayRequest, wake: Boolean = true) {
        scope.launch {
            save()
            panel = null
            error = null
            offer = null
            subtitle = ""
            markStart = null
            buffering = true
            pos = 0.0
            len = 0.0
            val p = runCatching { app.services.play(request) }.getOrElse {
                info = info ?: placeholder(request)
                failed(reasonOf(it))
                return@launch
            }
            info = p
            autoSkip = runCatching { brain.settings().firstOrNull { it.key == SettingKeys.AUTOSKIP }?.value == "On" }.getOrDefault(false)
            hasMarks = !p.live && runCatching { brain.marks(p.titleId) }.getOrNull()?.let { it.intro != null || it.outro != null } == true
            runCatching { player.open(p.url, p.start, p.live) }.onFailure {
                failed(reasonOf(it))
                return@launch
            }
            openedAt = System.currentTimeMillis()
            frameTried = false
            // a channel heads Home's "Continue watching live TV", with the version it plays in
            if (p.live) {
                runCatching { brain.watchedChannel(p.titleId, p.version, nowSeconds()) }
            }
            if (p.start > 0) app.showToast("Resuming from ${clock(p.start)}")
            if (wake) showControls() else p.channel?.let { app.showToast(PlayerWords.zapToast(it)) }
            saver?.cancel()
            saver = scope.launch {
                while (isActive) {
                    delay(SAVE_EVERY_MS)
                    if (!paused) save()
                }
            }
        }
    }

    private var exiting = false

    /**
     * Back: the position is saved and the left-off picture taken while the video is still on
     * screen (once the screen is gone there is no picture to take), then the player is left.
     */
    fun exit() {
        if (exiting) return
        exiting = true
        val p = info
        if (p?.key == null || error != null) {
            app.back()
            return
        }
        scope.launch {
            save()
            runCatching { app.services.keepFrame(p.key) }
            app.back()
        }
    }

    /** A title without a poster gets a frame of the stream, once per play. */
    private fun posterFrame() {
        val p = info ?: return
        if (frameTried || openedAt == 0L) return
        if (!FramePoster.due(pos, len, p.live, (System.currentTimeMillis() - openedAt) / 1000.0)) return
        frameTried = true
        scope.launch { runCatching { app.services.keepPosterFrame(p.titleId) } }
    }

    private fun placeholder(r: PlayRequest) = PlayInfo(r, "", 0.0, "", "", "", "#1B2433", emptyList(), 0, null, r.id)

    /** Leaving the player: save, keep the left-off picture, stop. Runs on the app's scope so it finishes. */
    fun leave() {
        saver?.cancel()
        unsubscribe?.invoke()
        unsubscribe = null
        val p = info
        val at = player.position()
        val length = player.duration() ?: len
        app.scope.launch {
            if (p?.key != null && length > 0) {
                runCatching { brain.savePosition(p.key, at, length, nowSeconds()) }
                runCatching { app.services.keepFrame(p.key) }
            }
            player.stop()
            app.changed()
        }
    }

    private suspend fun save() {
        val p = info ?: return
        val key = p.key ?: return
        val length = player.duration() ?: len
        if (length <= 0) return
        runCatching { brain.savePosition(key, player.position(), length, nowSeconds()) }
    }

    // ------------------------------------------------------------------ events

    private fun onEvent(e: PlayerEvent) {
        when (e) {
            PlayerEvent.Loaded -> { buffering = false; paused = false }
            is PlayerEvent.Position -> {
                pos = e.seconds
                buffering = false
                checkSkip()
                posterFrame()
            }
            is PlayerEvent.Duration -> len = e.seconds
            is PlayerEvent.Paused -> {
                paused = e.paused
                // paused (by the viewer, or the app going to the background): save, and keep the picture
                if (e.paused) scope.launch {
                    save()
                    info?.key?.let { runCatching { app.services.keepFrame(it) } }
                }
            }
            is PlayerEvent.Buffering -> buffering = e.buffering
            is PlayerEvent.Tracks -> {
                audio = e.tracks.filter { it.kind == TrackKind.AUDIO }
                subs = e.tracks.filter { it.kind == TrackKind.SUBTITLE }
            }
            is PlayerEvent.Subtitle -> subtitle = e.text
            is PlayerEvent.Error -> app.showToast(e.message)
            is PlayerEvent.Button -> mediaButton(e.button)
            is PlayerEvent.Ended -> when (val r = e.reason) {
                // the end: it stops there, paused, with the controls (Back leaves), as on the PC
                EndReason.Finished -> if (EndRule.staysAtEnd(live)) {
                    if (len > 0) pos = len
                    paused = true
                    buffering = false
                    showControls()
                    scope.launch { save() }
                }
                is EndReason.Error -> failed(r.message)
                EndReason.Stopped -> Unit
            }
        }
    }

    /** The words of a failure that are meant for the viewer: the player's own, or "No internet".
     *  Anything else could name the address, so it is left out. */
    private fun reasonOf(e: Throwable): String =
        if (e is PlayerException || e.javaClass == IllegalStateException::class.java) e.message.orEmpty() else ""

    private fun failed(reason: String) {
        buffering = false
        why = reason
        error = "This stream isn’t playing"
        controls = true
    }

    private fun checkSkip() {
        val p = info ?: return
        val key = p.key ?: return
        if (len <= 0) return
        val mine = ++offerAsk
        val at = pos
        scope.launch {
            var o = runCatching { brain.skipOffer(key, at, len) }.getOrNull()
            if (mine != offerAsk) return@launch
            // Settings › Skip intro automatically: jump past the marked intro
            if (o is SkipOffer.Intro && autoSkip) {
                player.seekTo(o.to)
                app.showToast("Intro skipped")
                o = null
            }
            offer = o
        }
    }

    // ------------------------------------------------------------------ the controls

    /** A message from the player's screen (the volume's words). */
    fun say(text: String) = app.showToast(text)

    fun touch() {
        touched++
        controls = true
    }

    fun showControls() {
        controls = true
        touched++
    }

    /** The 5 s clock ran out: hide, unless paused, a panel is open or something went wrong. */
    fun hideIfIdle() {
        if (!paused && panel == null && error == null && !buffering) controls = false
    }

    /**
     * A headphone or remote media button (not in the mockup), as on the PC: play and pause as
     * the on-screen button, next / previous channel on live TV, the next episode on a series;
     * the controls come back.
     */
    fun mediaButton(b: MediaButton) {
        val p = info ?: return
        if (error != null) return
        showControls()
        when (b) {
            MediaButton.PLAY -> if (live || player.isPaused()) togglePause()
            MediaButton.PAUSE -> if (live || !player.isPaused()) togglePause()
            MediaButton.NEXT -> if (live) zap(1) else if (p.seriesId != null) nextEpisode()
            MediaButton.PREVIOUS -> if (live) zap(-1)
        }
    }

    fun toggleControls() {
        if (controls) hideIfIdle() else showControls()
    }

    fun togglePause() {
        touch()
        if (live) {
            app.showToast("Live channels cannot be paused")
            return
        }
        if (player.isPaused()) player.play() else player.pause()
        flash++
    }

    /** ±10 s. With the controls on screen the time bar shows where; hidden, a message does ("+10s · 12:34"), as on the PC. */
    fun seekBy(d: Double) {
        val hidden = !controls
        if (!hidden) touch()
        if (live) return
        player.seekBy(d)
        pos = player.position()
        if (hidden) app.showToast(PlayerWords.seekToast(d, pos))
    }

    fun seekTo(fraction: Float) {
        touch()
        if (live || len <= 0) return
        player.seekTo(len * fraction)
        pos = player.position()
    }

    fun skip() {
        touch()
        when (val o = offer ?: return) {
            is SkipOffer.Intro -> { player.seekTo(o.to); pos = player.position() }
            // "Skip credits" (a movie, the last episode): to the end, and stay there, as on the PC
            is SkipOffer.Next -> if (o.next != null) start(PlayRequest(PlayKind.EPISODE, o.next!!)) else if (len > 0) { player.seekTo(len); pos = len }
        }
        offer = null
    }

    /** I or O: skip the intro or outro if it is on offer now, else say why not (the PC's words). */
    fun skipKey(intro: Boolean) {
        touch()
        val p = info ?: return
        val o = offer
        if (o != null && (o is SkipOffer.Intro) == intro) {
            skip()
            return
        }
        scope.launch {
            val m = runCatching { brain.marks(p.titleId) }.getOrNull()
            val name = if (intro) "intro" else "outro"
            val none = if (intro) m?.intro == null else m?.outro == null
            app.showToast(if (none) "No $name marked yet · use Mark $name" else "Not in the $name now")
        }
    }

    /** 0 to 9: jump to 0% to 90%; with the controls hidden a toast says where ("30% · 12:34"). */
    fun jump(tenths: Int, hidden: Boolean) {
        if (live || len <= 0) return
        if (!hidden) touch()
        player.seekTo(len * tenths / 10.0)
        pos = player.position()
        if (hidden) app.showToast(PlayerWords.jumpToast(tenths, pos))
    }

    /**
     * Previous (-1) or next (+1) channel, through all channels in number order, as on the PC.
     * With the controls hidden they stay hidden and a message names the channel ("7 · Nile Sports").
     */
    fun zap(step: Int) {
        val hidden = !controls
        if (!hidden) touch()
        val p = info ?: return
        if (!p.live) return
        scope.launch {
            if (zapList.isEmpty()) zapList = runCatching { brain.channels("All", emptyMap(), 0, ALL_CHANNELS).items.map { it.id } }.getOrDefault(emptyList())
            val next = PlayerWords.zapTo(zapList, p.titleId, step) ?: return@launch
            start(PlayRequest(PlayKind.LIVE, next, 0, p.category), wake = !hidden)
        }
    }

    fun nextEpisode() {
        touch()
        val p = info ?: return
        scope.launch {
            val n = runCatching { brain.nextEpisode(p.request.id) }.getOrNull()
            if (n == null) app.showToast("This is the last episode") else start(PlayRequest(PlayKind.EPISODE, n))
        }
    }

    fun toggleFavourite() {
        touch()
        val p = info ?: return
        val c = p.channel ?: return
        scope.launch {
            val on = runCatching { brain.setFavourite(c.id, !c.fav, nowSeconds()) }.getOrNull() ?: return@launch
            info = p.copy(channel = c.copy(fav = on))
            app.showToast(if (on) "Added to favourites" else "Removed from favourites")
            app.changed()
        }
    }

    fun tryAgain() {
        val p = info ?: return
        app.showToast("Trying again…")
        start(p.request)
    }

    /** A channel's next version, or a film's next copy. */
    fun tryAnother() {
        val p = info ?: return
        if (p.versions.size < 2) return
        val v = (p.version + 1) % p.versions.size
        app.showToast("Trying ${p.versions[v]}")
        start(p.request.copy(version = v))
    }

    fun chooseVersion(v: Int) {
        val p = info ?: return
        if (v == p.version) { panel = null; return }
        app.showToast("Trying ${p.versions.getOrElse(v) { "" }}")
        start(p.request.copy(version = v))
    }

    // ------------------------------------------------------------------ panels

    fun open(which: Panel) {
        touch()
        val p = info ?: return
        when (which) {
            Panel.CHANNELS -> scope.launch {
                // the channel's own category, as on the PC
                channels = runCatching { brain.channels(p.shelf ?: "All", emptyMap(), 0, ALL_CHANNELS).items }.getOrDefault(emptyList())
                panel = which
            }
            Panel.EPISODES -> scope.launch {
                val series = p.seriesId ?: return@launch
                val first = runCatching { brain.detail(series, p.season) }.getOrNull()
                val lines = mutableListOf<EpisodeLine>()
                if (first != null) {
                    first.episodes.forEach { lines += EpisodeLine.Ep(it, it.key == p.request.id) }
                    for (s in first.seasons.indices.map { it + 1 }.filter { it != p.season }) {
                        val d = runCatching { brain.detail(series, s) }.getOrNull() ?: continue
                        lines += EpisodeLine.Head("Season $s")
                        d.episodes.forEach { lines += EpisodeLine.Ep(it, it.key == p.request.id) }
                    }
                }
                episodes = lines
                panel = which
            }
            Panel.SETTINGS -> scope.launch {
                hasMarks = !p.live && runCatching { brain.marks(p.titleId) }.getOrNull()?.let { it.intro != null || it.outro != null } == true
                panel = which
            }
            else -> panel = which
        }
    }

    /** Back inside a panel: Audio and subtitles returns to Settings; any other closes. True when a panel was open. */
    fun panelBack(): Boolean {
        val now = panel ?: return false
        panel = if (now == Panel.TRACKS) Panel.SETTINGS else null
        touch()
        return true
    }

    fun closePanel() {
        panel = null
        touch()
    }

    fun selectAudio(t: Track) {
        player.selectAudio(t.id)
        app.showToast("Audio: ${t.label}")
    }

    fun selectSubtitle(t: Track?) {
        player.selectSubtitle(t?.id)
        app.showToast("Subtitles: ${t?.label ?: "Off"}")
    }

    // ------------------------------------------------------------------ skip marks

    fun markIntro() {
        val p = info ?: return
        val at = player.position().toLong().toDouble()
        val start = markStart
        if (start == null) {
            markStart = at
            app.showToast("Intro starts at ${clock(at)} · press again where it ends")
            panel = null
            return
        }
        markStart = null
        panel = null
        scope.launch {
            runCatching { brain.setIntro(p.titleId, start, at) }.onFailure { app.showToast(it.message ?: ""); return@launch }
            hasMarks = true
            app.showToast("Intro marked ${clock(start)} – ${clock(at)}" + if (p.seriesId != null) " for every episode" else "")
            checkSkip()
        }
    }

    fun markOutro() {
        val p = info ?: return
        val fromEnd = (len - player.position()).coerceAtLeast(0.0).toLong().toDouble()
        panel = null
        scope.launch {
            runCatching { brain.setOutro(p.titleId, fromEnd) }
            hasMarks = true
            app.showToast("Credits marked: the last ${clock(fromEnd)}" + if (p.seriesId != null) " of every episode" else "")
            checkSkip()
        }
    }

    fun clearMarks() {
        val p = info ?: return
        panel = null
        scope.launch {
            runCatching { brain.clearMarks(p.titleId) }
            hasMarks = false
            offer = null
            app.showToast("Marks cleared")
        }
    }
}
