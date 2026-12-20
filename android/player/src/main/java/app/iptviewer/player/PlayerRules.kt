// The player's decisions that need no device: what an ExoPlayer error means in plain words,
// which errors are worth reconnecting for, and which tracks the settings choose. Tested on the PC.
package app.iptviewer.player

import androidx.media3.common.PlaybackException

/** The "Preferred audio" and "Subtitles by default" settings, as the brain writes them. */
data class TrackPreferences(
    /** "Arabic", "English", "Original" (keep the stream's own), or null for the stream's own */
    val audio: String? = null,
    /** "Off", "Arabic", "English"; null is Off */
    val subs: String? = null,
)

/** What the track selector is told before a stream opens. */
data class TrackChoice(
    /** a two-letter language code, or null to keep the stream's own default */
    val audioLanguage: String?,
    /** a two-letter language code for subtitles, or null when [subtitlesOff] */
    val textLanguage: String?,
    val subtitlesOff: Boolean,
)

object PlayerRules {
    const val CANNOT_REACH = "The stream could not be reached or the connection was lost."
    const val REFUSED = "The provider did not send this stream."
    const val CANNOT_DECODE = "This phone cannot play this stream's format."
    const val CANNOT_READ = "This stream's format could not be read."
    const val PROTECTED = "This stream is protected and cannot be played."
    const val NOT_PLAYING = "This stream isn't playing."
    const val TOO_SLOW = "The stream did not start in time."
    const val LIVE_STOPPED = "The channel stopped sending."

    /** Plain words for an ExoPlayer error code. Never contains the address. */
    fun message(errorCode: Int): String = when (errorCode) {
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE,
        PlaybackException.ERROR_CODE_TIMEOUT,
        PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW,
        -> CANNOT_REACH

        PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS,
        PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND,
        PlaybackException.ERROR_CODE_IO_NO_PERMISSION,
        PlaybackException.ERROR_CODE_IO_CLEARTEXT_NOT_PERMITTED,
        PlaybackException.ERROR_CODE_IO_INVALID_HTTP_CONTENT_TYPE,
        -> REFUSED

        PlaybackException.ERROR_CODE_DECODER_INIT_FAILED,
        PlaybackException.ERROR_CODE_DECODER_QUERY_FAILED,
        PlaybackException.ERROR_CODE_DECODING_FAILED,
        PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES,
        PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
        PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED,
        PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED,
        -> CANNOT_DECODE

        PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED,
        -> CANNOT_READ

        in 6000..6999 -> PROTECTED // the DRM errors
        else -> NOT_PLAYING
    }

    /**
     * Whether the player should reopen the stream (after a short wait) before reporting the
     * error: a dropped connection, a stalled server, a live stream that fell behind or sent a
     * broken piece. Format and decoder errors never get better by retrying.
     */
    fun worthReconnecting(errorCode: Int, live: Boolean): Boolean = when (errorCode) {
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        PlaybackException.ERROR_CODE_TIMEOUT,
        PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW,
        -> true
        // a live channel's server often answers 5xx or sends a torn TS piece for a moment
        PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS,
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
        -> live
        else -> false
    }

    /** How long to wait before reconnect attempt [attempt] (1, 2, 3 …). */
    fun reconnectDelayMs(attempt: Int): Long = (1000L shl (attempt - 1).coerceIn(0, 3)).coerceAtMost(8000L)

    /** How many times a dropped stream is reopened before the error is reported. */
    const val RECONNECT_ATTEMPTS = 4

    /** Whether an address is an HLS playlist (every movie of the provider is one). */
    fun isHls(url: String): Boolean {
        val path = url.substringBefore('#').substringBefore('?').lowercase()
        return path.endsWith(".m3u8") || path.endsWith(".m3u")
    }

    // The address does not always tell the format: providers answer a live channel's ".ts"
    // address with an HLS playlist. The PC's player looks at what arrives; these rules do the
    // same by trying the other way when nothing could read the stream.

    /** Opens as an HLS playlist: the address says so, or live channels came as playlists this run. */
    fun openAsHls(url: String, live: Boolean, liveCameAsHls: Boolean): Boolean = isHls(url) || (live && liveCameAsHls)

    /** No format could read the stream, and it was not opened as a playlist yet: try it as one. */
    fun retryAsHls(errorCode: Int, triedHls: Boolean): Boolean =
        errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED && !triedHls

    /**
     * Opened as a playlist only because earlier channels were, and it could not be read as one:
     * try the plain stream again (and stop assuming playlists).
     */
    fun retryAsPlain(errorCode: Int, hlsByMemory: Boolean): Boolean =
        hlsByMemory && errorCode in PARSING_ERRORS

    private val PARSING_ERRORS = setOf(
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED,
    )

    /** Subtitles sent as pictures (Blu-ray, DVD, DVB): they cannot be drawn in the app's font. */
    fun isPictureSubtitle(mime: String?): Boolean =
        mime?.lowercase() in setOf("application/pgs", "application/vobsub", "application/dvbsubs")

    /** The subtitle line to show for the cues on screen: their texts, one per line, Windows line ends removed. */
    fun cueText(texts: List<String>): String =
        texts.map { it.replace("\r\n", "\n").replace('\r', '\n').trim() }.filter { it.isNotEmpty() }.joinToString("\n")

    /** When the phone has no decoder for the picture (for example HEVC on an older phone). */
    fun cannotShowPicture(codec: String?): String =
        if (codec != null) "This phone cannot play this video's picture ($codec)." else "This phone cannot play this video's picture."

    /** When the phone has no decoder for any of the sound tracks (for example AC3): the picture plays silent. */
    fun cannotPlaySound(codec: String?): String =
        (if (codec != null) "This phone cannot play this video's sound ($codec)." else "This phone cannot play this video's sound.") +
            " The picture plays without sound."

    /** What the track selector is told for these settings. */
    fun choice(prefs: TrackPreferences): TrackChoice {
        val audio = prefs.audio?.takeUnless { it.equals("Original", ignoreCase = true) }?.let(TrackNames::codeFor)
        val subsName = prefs.subs?.takeUnless { it.equals("Off", ignoreCase = true) }
        val subsCode = subsName?.let(TrackNames::codeFor)
        return TrackChoice(audioLanguage = audio, textLanguage = subsCode, subtitlesOff = subsCode == null)
    }

    /** The first track tagged with the language, else the first untagged one whose title names it. */
    private fun find(tracks: List<Track>, name: String): Track? =
        tracks.firstOrNull { TrackNames.isLanguage(it.lang, name) }
            ?: tracks.firstOrNull { TrackNames.languageName(it.lang) == null && it.title?.contains(name, ignoreCase = true) == true }

    /**
     * The audio track the setting asks for among [audio], or null to keep the one playing
     * ("Original", no setting, or no track in that language).
     */
    fun pickAudio(audio: List<Track>, prefs: TrackPreferences): Int? {
        val want = prefs.audio?.takeUnless { it.equals("Original", ignoreCase = true) } ?: return null
        val match = find(audio, want) ?: return null
        return if (match.selected) null else match.id
    }

    /** The subtitle track the setting asks for among [subs], or null for subtitles off. */
    fun pickSubtitle(subs: List<Track>, prefs: TrackPreferences): Int? {
        val want = prefs.subs?.takeUnless { it.equals("Off", ignoreCase = true) } ?: return null
        return find(subs, want)?.id
    }
}
