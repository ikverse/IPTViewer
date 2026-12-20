// The video player's contract: the Android side of the Player in
// samsung/contract/platform.d.ts, plus grabbing a frame for the "where I left off" picture
// (which the TV cannot do). The real one (Media3 / ExoPlayer) is round 2's, with the Compose
// surface that shows the video; FakePlayer is the stand-in.
package app.iptviewer.player

/** Removes a listener added with [Player.on]. */
typealias Unsubscribe = () -> Unit

enum class TrackKind { AUDIO, SUBTITLE }

/** One audio or subtitle track of the current stream. */
data class Track(
    /** unique per kind within the current stream; pass it to [Player.selectAudio] / [Player.selectSubtitle] */
    val id: Int,
    val kind: TrackKind,
    /**
     * A name to show as it is: the language's name ("Arabic", "English"), else the stream's
     * own title, else "Track 1", "Track 2"; two with the same name are numbered.
     */
    val label: String,
    /** the language code as the stream gives it ("ara", "eng"), if any */
    val lang: String? = null,
    /** the stream's own title for the track, if any */
    val title: String? = null,
    /** "AC3", "AAC" … if the player reports it */
    val codec: String? = null,
    val selected: Boolean = false,
)

/** Why playback ended. */
sealed interface EndReason {
    /** the end of the stream was reached */
    data object Finished : EndReason

    /** [Player.stop] or a new [Player.open] replaced it */
    data object Stopped : EndReason

    /** playback failed; [message] says why in plain words (never a stream address) */
    data class Error(val message: String) : EndReason
}

/** Something that happened in the player. Same events as the PC and Samsung players. */
sealed interface PlayerEvent {
    /** the stream was opened and is about to play */
    data object Loaded : PlayerEvent

    /** the position: about 4 times a second while playing, and after each seek */
    data class Position(val seconds: Double) : PlayerEvent

    /** the length is known; live channels never send this */
    data class Duration(val seconds: Double) : PlayerEvent

    data class Paused(val paused: Boolean) : PlayerEvent

    /** waiting for the network (true) or playing again (false) */
    data class Buffering(val buffering: Boolean, val percent: Int? = null) : PlayerEvent

    /** new stream, or the selection changed: the full list of both kinds */
    data class Tracks(val tracks: List<Track>) : PlayerEvent

    /** playback ended; the player is idle until the next [Player.open] */
    data class Ended(val reason: EndReason) : PlayerEvent

    /**
     * A subtitle line to show now, while subtitles are on, so the screens can draw it in the
     * app's own style; empty [text] clears it. Lines may contain "\n".
     */
    data class Subtitle(val text: String) : PlayerEvent

    /** an error that does not end playback (for example a track could not be chosen) */
    data class Error(val message: String) : PlayerEvent

    /**
     * A headphone or remote media button (not in the mockup), wired or Bluetooth. The player
     * does nothing with it itself: the screens decide (play and pause as the on-screen button,
     * next / previous channel on live TV, the next episode on a series).
     */
    data class Button(val button: MediaButton) : PlayerEvent
}

/** The media buttons [PlayerEvent.Button] reports. */
enum class MediaButton { PLAY, PAUSE, NEXT, PREVIOUS }

/** The player could not open a stream. [message] is plain words, never the address. */
class PlayerException(message: String) : Exception(message)

/**
 * The video player. One per app. Times are seconds. Call it from the main thread; events
 * arrive on the main thread.
 */
interface Player {
    /**
     * Opens a stream and starts playing it from [startSeconds] (ignored when [live]).
     * Replaces any stream already open. Throws [PlayerException] when it cannot be opened.
     * The address holds the login: the player never logs or shows it.
     */
    suspend fun open(url: String, startSeconds: Double = 0.0, live: Boolean = false)

    fun play()
    fun pause()

    /** Jumps to a time, clamped to the stream. Does nothing on live channels. */
    fun seekTo(seconds: Double)

    /** Moves by a number of seconds (negative goes back). */
    fun seekBy(deltaSeconds: Double)

    /** Stops and closes the stream. Sends [PlayerEvent.Ended] with [EndReason.Stopped]. */
    fun stop()

    /** The position in seconds (0 when nothing is open). */
    fun position(): Double

    /** The length in seconds, or null for live channels or while unknown. */
    fun duration(): Double?

    fun isPaused(): Boolean

    /** True while a stream is open (playing, paused or buffering). */
    fun isOpen(): Boolean

    fun audioTracks(): List<Track>
    fun subtitleTracks(): List<Track>
    fun selectAudio(id: Int)

    /** Chooses a subtitle track, or null to turn subtitles off. */
    fun selectSubtitle(id: Int?)

    fun on(listener: (PlayerEvent) -> Unit): Unsubscribe

    /**
     * The picture on screen now, as JPEG bytes at most [maxWidth] pixels wide, for the "where
     * I left off" picture; null when there is none (nothing open, a live channel, or the
     * device cannot read the frame).
     */
    suspend fun grabFrame(maxWidth: Int = 480): ByteArray?
}
