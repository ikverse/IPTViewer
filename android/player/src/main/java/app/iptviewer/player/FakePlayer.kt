package app.iptviewer.player

import java.util.concurrent.CopyOnWriteArrayList

/**
 * A stand-in player with a clock that moves only when told to ([advance]), so screens and
 * tests can be driven step by step. It plays made-up streams: [streams] maps an address to
 * its length in seconds (null: a live channel). Opening an address it does not know throws
 * [PlayerException]. Every open stream has two audio tracks and two subtitle tracks.
 */
class FakePlayer(
    val streams: MutableMap<String, Double?> = mutableMapOf(),
    /** what [grabFrame] answers while a recorded stream is open */
    var frame: ByteArray? = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte()),
) : Player {
    private val listeners = CopyOnWriteArrayList<(PlayerEvent) -> Unit>()
    private var url: String? = null
    private var length: Double? = null
    private var pos = 0.0
    private var paused = false
    private var buffering = false
    private var audio = listOf(
        Track(0, TrackKind.AUDIO, "Arabic", lang = "ara", codec = "AAC", selected = true),
        Track(1, TrackKind.AUDIO, "English", lang = "eng", codec = "AC3"),
    )
    private var subs = listOf(
        Track(0, TrackKind.SUBTITLE, "Arabic", lang = "ara"),
        Track(1, TrackKind.SUBTITLE, "English", lang = "eng"),
    )

    private fun send(e: PlayerEvent) {
        for (l in listeners) l(e)
    }

    private fun live() = url != null && length == null

    override suspend fun open(url: String, startSeconds: Double, live: Boolean) {
        if (this.url != null) close(EndReason.Stopped)
        if (url !in streams) throw PlayerException("This stream could not be opened.")
        this.url = url
        length = if (live) null else streams[url]
        pos = if (length == null) 0.0 else startSeconds.coerceIn(0.0, length!!)
        paused = false
        buffering = false
        send(PlayerEvent.Loaded)
        length?.let { send(PlayerEvent.Duration(it)) }
        send(PlayerEvent.Tracks(audio + subs))
        send(PlayerEvent.Position(pos))
    }

    private fun close(reason: EndReason) {
        url = null
        length = null
        pos = 0.0
        send(PlayerEvent.Ended(reason))
    }

    /** Moves the clock: plays [seconds] if playing and not buffering; ends at the length. */
    fun advance(seconds: Double) {
        if (url == null || paused || buffering) return
        pos += seconds
        val len = length
        if (len != null && pos >= len) {
            pos = len
            send(PlayerEvent.Position(pos))
            close(EndReason.Finished)
            return
        }
        send(PlayerEvent.Position(pos))
    }

    /** Starts or ends a wait for the network. */
    fun setBuffering(on: Boolean) {
        if (url == null || on == buffering) return
        buffering = on
        send(PlayerEvent.Buffering(on, if (on) 0 else 100))
    }

    /** Ends playback with an error, as a broken stream would. */
    fun fail(message: String = "The stream stopped.") {
        if (url != null) close(EndReason.Error(message))
    }

    override fun play() {
        if (url == null || !paused) return
        paused = false
        send(PlayerEvent.Paused(false))
    }

    override fun pause() {
        if (url == null || paused) return
        paused = true
        send(PlayerEvent.Paused(true))
    }

    override fun seekTo(seconds: Double) {
        val len = length ?: return
        pos = seconds.coerceIn(0.0, len)
        send(PlayerEvent.Position(pos))
    }

    override fun seekBy(deltaSeconds: Double) = seekTo(pos + deltaSeconds)

    override fun stop() {
        if (url != null) close(EndReason.Stopped)
    }

    override fun position(): Double = pos
    override fun duration(): Double? = length
    override fun isPaused(): Boolean = paused
    override fun isOpen(): Boolean = url != null
    override fun audioTracks(): List<Track> = if (url == null) emptyList() else audio
    override fun subtitleTracks(): List<Track> = if (url == null) emptyList() else subs

    override fun selectAudio(id: Int) {
        if (url == null || audio.none { it.id == id }) return
        audio = audio.map { it.copy(selected = it.id == id) }
        send(PlayerEvent.Tracks(audio + subs))
    }

    override fun selectSubtitle(id: Int?) {
        if (url == null) return
        subs = subs.map { it.copy(selected = it.id == id) }
        send(PlayerEvent.Tracks(audio + subs))
        if (id == null) send(PlayerEvent.Subtitle(""))
    }

    override fun on(listener: (PlayerEvent) -> Unit): Unsubscribe {
        listeners += listener
        return { listeners -= listener }
    }

    override suspend fun grabFrame(maxWidth: Int): ByteArray? = if (url == null || live()) null else frame
}
