// The player's pure decisions: track names, error words, reconnecting, settings to tracks.
package app.iptviewer.player

import androidx.media3.common.PlaybackException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerRulesTest {
    private fun a(id: Int, lang: String? = null, title: String? = null, selected: Boolean = false) =
        RawTrack(id, TrackKind.AUDIO, lang, title, null, selected)

    private fun s(id: Int, lang: String? = null, title: String? = null, selected: Boolean = false) =
        RawTrack(id, TrackKind.SUBTITLE, lang, title, null, selected)

    // ------------------------------------------------------------------------ names

    @Test
    fun language_names() {
        assertEquals("Arabic", TrackNames.languageName("ar"))
        assertEquals("Arabic", TrackNames.languageName("ara"))
        assertEquals("Arabic", TrackNames.languageName("ar-EG"))
        assertEquals("English", TrackNames.languageName("EN_us"))
        assertEquals("Hebrew", TrackNames.languageName("iw")) // the old code Android still gives
        assertNull(TrackNames.languageName("und"))
        assertNull(TrackNames.languageName(""))
        assertNull(TrackNames.languageName(null))
        assertEquals("XYZ", TrackNames.languageName("xyz"))
        assertNull(TrackNames.languageName("not a code"))
    }

    @Test
    fun labels_language_then_title_then_number() {
        val labels = TrackNames.label(
            listOf(a(0, "ara"), a(1, null, "Director's comments"), a(2, "und"), a(3, null, "audio/mp4a-latm"), s(0, "eng"), s(1)),
        ).map { it.label }
        assertEquals(listOf("Arabic", "Director's comments", "Track 3", "Track 4", "English", "Track 2"), labels)
    }

    @Test
    fun repeated_names_are_numbered() {
        val labels = TrackNames.label(listOf(a(0, "en"), a(1, "eng"), a(2, "ar"), s(0, "en"), s(1, "fr"))).map { it.label }
        assertEquals(listOf("English 1", "English 2", "Arabic", "English", "French"), labels)
    }

    @Test
    fun labels_keep_the_rest() {
        val t = TrackNames.label(listOf(RawTrack(4, TrackKind.AUDIO, "ar", "Main", "AC3", true))).single()
        assertEquals(Track(4, TrackKind.AUDIO, "Arabic", "ar", "Main", "AC3", true), t)
    }

    @Test
    fun codec_names() {
        assertEquals("AC3", TrackNames.codecName("audio/ac3"))
        assertEquals("E-AC3", TrackNames.codecName("audio/eac3"))
        assertEquals("AAC", TrackNames.codecName("audio/mp4a-latm"))
        assertEquals("HEVC", TrackNames.codecName("video/hevc"))
        assertEquals("SRT", TrackNames.codecName("application/x-subrip"))
        assertNull(TrackNames.codecName("audio/x-unknown"))
        assertNull(TrackNames.codecName(null))
    }

    // ------------------------------------------------------------------------ errors

    @Test
    fun error_words() {
        assertEquals(PlayerRules.CANNOT_REACH, PlayerRules.message(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED))
        assertEquals(PlayerRules.CANNOT_REACH, PlayerRules.message(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT))
        assertEquals(PlayerRules.REFUSED, PlayerRules.message(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS))
        assertEquals(PlayerRules.CANNOT_DECODE, PlayerRules.message(PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED))
        assertEquals(PlayerRules.CANNOT_DECODE, PlayerRules.message(PlaybackException.ERROR_CODE_DECODER_INIT_FAILED))
        assertEquals(PlayerRules.CANNOT_READ, PlayerRules.message(PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED))
        assertEquals(PlayerRules.PROTECTED, PlayerRules.message(PlaybackException.ERROR_CODE_DRM_UNSPECIFIED))
        assertEquals(PlayerRules.NOT_PLAYING, PlayerRules.message(PlaybackException.ERROR_CODE_UNSPECIFIED))
        assertEquals(PlayerRules.NOT_PLAYING, PlayerRules.message(99999))
    }

    @Test
    fun error_words_never_hold_an_address() {
        for (code in 0..8000) {
            val m = PlayerRules.message(code)
            assertFalse(m, m.contains("http") || m.contains("/"))
        }
    }

    @Test
    fun what_is_worth_reconnecting() {
        assertTrue(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED, live = false))
        assertTrue(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW, live = true))
        assertTrue(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS, live = true))
        assertFalse(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS, live = false))
        assertTrue(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED, live = true))
        assertFalse(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED, live = true))
        assertFalse(PlayerRules.worthReconnecting(PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED, live = true))
        assertEquals(listOf(1000L, 2000L, 4000L, 8000L, 8000L), (1..5).map(PlayerRules::reconnectDelayMs))
    }

    @Test
    fun missing_decoders_in_plain_words() {
        assertEquals("This phone cannot play this video's picture (HEVC).", PlayerRules.cannotShowPicture("HEVC"))
        assertEquals("This phone cannot play this video's sound (AC3). The picture plays without sound.", PlayerRules.cannotPlaySound("AC3"))
        assertEquals("This phone cannot play this video's sound. The picture plays without sound.", PlayerRules.cannotPlaySound(null))
    }

    // ------------------------------------------------------------------------ streams and lines

    @Test
    fun ts_channel_that_comes_as_a_playlist() {
        val ts = "http://h:8080/live/u/p/1.ts"
        val unreadable = PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED
        // first channel: opened plain, nothing could read it, tried again as a playlist once
        assertFalse(PlayerRules.openAsHls(ts, live = true, liveCameAsHls = false))
        assertTrue(PlayerRules.retryAsHls(unreadable, triedHls = false))
        assertFalse(PlayerRules.retryAsHls(unreadable, triedHls = true))
        assertFalse(PlayerRules.retryAsHls(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS, triedHls = false))
        // later channels open as playlists at once; movies keep going by their address
        assertTrue(PlayerRules.openAsHls(ts, live = true, liveCameAsHls = true))
        assertFalse(PlayerRules.openAsHls("http://h/movie/u/p/2.mkv", live = false, liveCameAsHls = true))
        assertTrue(PlayerRules.openAsHls("http://h/movie/u/p/2.m3u8", live = false, liveCameAsHls = false))
        // a playlist guess that fails to parse goes back to the plain stream; a real playlist does not
        assertTrue(PlayerRules.retryAsPlain(PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED, hlsByMemory = true))
        assertFalse(PlayerRules.retryAsPlain(PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED, hlsByMemory = false))
        assertFalse(PlayerRules.retryAsPlain(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS, hlsByMemory = true))
    }

    @Test
    fun hls_addresses() {
        assertTrue(PlayerRules.isHls("http://h:8080/movie/u/p/123.m3u8"))
        assertTrue(PlayerRules.isHls("http://h/live/u/p/1.M3U8?token=x"))
        assertFalse(PlayerRules.isHls("http://h/live/u/p/1.ts"))
        assertFalse(PlayerRules.isHls("http://h/series/u/p/9.mkv"))
    }

    @Test
    fun subtitle_lines() {
        assertEquals("one\ntwo", PlayerRules.cueText(listOf(" one\r\n", "", "two")))
        assertEquals("a\nb", PlayerRules.cueText(listOf("a\r\nb")))
        assertEquals("", PlayerRules.cueText(emptyList()))
        assertTrue(PlayerRules.isPictureSubtitle("application/pgs"))
        assertFalse(PlayerRules.isPictureSubtitle("application/x-subrip"))
    }

    // ------------------------------------------------------------------------ settings to tracks

    @Test
    fun settings_to_the_track_selector() {
        assertEquals(TrackChoice("ar", null, true), PlayerRules.choice(TrackPreferences("Arabic", "Off")))
        assertEquals(TrackChoice("en", "ar", false), PlayerRules.choice(TrackPreferences("English", "Arabic")))
        assertEquals(TrackChoice(null, "en", false), PlayerRules.choice(TrackPreferences("Original", "English")))
        assertEquals(TrackChoice(null, null, true), PlayerRules.choice(TrackPreferences()))
    }

    @Test
    fun settings_pick_tracks_after_opening() {
        val audio = TrackNames.label(listOf(a(0, "eng", selected = true), a(1, null, "Arabic dub"), a(2, "ara")))
        // by language first, else by a title that names it
        assertEquals(2, PlayerRules.pickAudio(audio, TrackPreferences(audio = "Arabic")))
        assertEquals(1, PlayerRules.pickAudio(audio.filter { it.id != 2 }, TrackPreferences(audio = "Arabic")))
        // already playing, "Original", or not there: keep what plays
        assertNull(PlayerRules.pickAudio(audio, TrackPreferences(audio = "English")))
        assertNull(PlayerRules.pickAudio(audio, TrackPreferences(audio = "Original")))
        assertNull(PlayerRules.pickAudio(audio, TrackPreferences(audio = "French")))

        val subs = TrackNames.label(listOf(s(0, "en"), s(1, "ar-EG")))
        assertEquals(1, PlayerRules.pickSubtitle(subs, TrackPreferences(subs = "Arabic")))
        assertEquals(0, PlayerRules.pickSubtitle(subs, TrackPreferences(subs = "English")))
        assertNull(PlayerRules.pickSubtitle(subs, TrackPreferences(subs = "Off")))
        assertNull(PlayerRules.pickSubtitle(subs.take(1), TrackPreferences(subs = "Arabic")))
    }
}
