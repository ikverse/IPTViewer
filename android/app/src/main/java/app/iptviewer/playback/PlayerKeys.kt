// The player's keyboard shortcuts, as the PC has them (pc/crates/ui/src/controller.rs,
// player_key), for a keyboard attached to a phone, tablet or foldable. A pure mapping from a key
// to what it does, so it can be tested without a player.
package app.iptviewer.playback

import android.content.Context
import android.media.AudioManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.key.Key
import app.iptviewer.player.MediaButton

sealed interface PlayerKey {
    data object Pause : PlayerKey
    data class Seek(val forward: Boolean) : PlayerKey
    data class Zap(val step: Int) : PlayerKey
    data class Volume(val up: Boolean) : PlayerKey
    data object Mute : PlayerKey
    data object FullScreen : PlayerKey
    data object Tracks : PlayerKey
    data object Channels : PlayerKey
    data object NextEpisode : PlayerKey
    data class Skip(val intro: Boolean) : PlayerKey
    data class Jump(val tenths: Int) : PlayerKey

    /** Esc: leave full screen first, then as Back. */
    data object Escape : PlayerKey

    /** Backspace: a panel first, then leave the player. */
    data object Back : PlayerKey

    /** A media key that is not play/pause (a keyboard's or a headset's): as the media session's buttons. */
    data class Media(val button: MediaButton) : PlayerKey

    /** Any other key while the controls are hidden: show them. */
    data object Show : PlayerKey
}

object PlayerKeys {
    private val digits = listOf(Key.Zero, Key.One, Key.Two, Key.Three, Key.Four, Key.Five, Key.Six, Key.Seven, Key.Eight, Key.Nine)

    /**
     * What [key] does; null: let it through (to the focused control). [hidden]: the controls are
     * not on screen, so the arrows work the video. [panel]: a side panel is open, so only Esc,
     * Backspace and play/pause act and the rest go to the panel.
     */
    fun action(key: Key, live: Boolean, series: Boolean, hidden: Boolean, panel: Boolean): PlayerKey? {
        when (key) {
            Key.Escape -> return PlayerKey.Escape
            Key.Backspace -> return PlayerKey.Back
            Key.Spacebar, Key.MediaPlayPause, Key.HeadsetHook -> return PlayerKey.Pause
            Key.MediaPlay -> return PlayerKey.Media(MediaButton.PLAY)
            Key.MediaPause -> return PlayerKey.Media(MediaButton.PAUSE)
            Key.MediaNext -> return PlayerKey.Media(MediaButton.NEXT)
            Key.MediaPrevious -> return PlayerKey.Media(MediaButton.PREVIOUS)
            Key.MediaRewind -> return PlayerKey.Seek(false)
            Key.MediaFastForward -> return PlayerKey.Seek(true)
            Key.ChannelUp -> return PlayerKey.Zap(1)
            Key.ChannelDown -> return PlayerKey.Zap(-1)
        }
        if (panel) return null
        when (key) {
            Key.K -> return PlayerKey.Pause
            Key.M -> return PlayerKey.Mute
            Key.F -> return PlayerKey.FullScreen
            Key.S, Key.A -> return PlayerKey.Tracks
            Key.C -> return if (live) PlayerKey.Channels else null
            Key.N -> return if (series) PlayerKey.NextEpisode else null
            Key.I -> return if (!live) PlayerKey.Skip(intro = true) else null
            Key.O -> return if (!live) PlayerKey.Skip(intro = false) else null
        }
        val d = digits.indexOf(key)
        if (d >= 0) return if (!live) PlayerKey.Jump(d) else null
        if (hidden) {
            when (key) {
                Key.DirectionLeft, Key.DirectionRight -> {
                    val fwd = key == Key.DirectionRight
                    return if (live) PlayerKey.Zap(if (fwd) 1 else -1) else PlayerKey.Seek(fwd)
                }
                Key.DirectionUp, Key.DirectionDown -> return PlayerKey.Volume(key == Key.DirectionUp)
            }
            return PlayerKey.Show
        }
        return null
    }
}

/**
 * The device's media volume, in the PC's steps of 5%, with the PC's words. Android's own
 * volume (the phone's keys move the same level), so the player itself is left at full.
 */
class DeviceVolume(context: Context) {
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    private var before = 50

    /** 0..100, as the bar shows it (0 while muted) */
    var shown by mutableIntStateOf(0)
        private set
    var muted by mutableStateOf(false)
        private set

    init { refresh() }

    private fun max() = audio?.getStreamMaxVolume(AudioManager.STREAM_MUSIC)?.coerceAtLeast(1) ?: 1
    private fun percent() = ((audio?.getStreamVolume(AudioManager.STREAM_MUSIC) ?: 0) * 100 + max() / 2) / max()
    private fun isMuted() = audio?.isStreamMute(AudioManager.STREAM_MUSIC) == true || percent() == 0

    /** Reads the level again (the phone's own keys may have moved it). */
    fun refresh() {
        muted = isMuted()
        shown = if (muted) 0 else percent()
    }

    /** Sets the level (0..100; it also unmutes); returns it. The volume bar. */
    fun set(pct: Int): Int {
        val a = audio ?: return 0
        val level = (pct.coerceIn(0, 100) * max() + 50) / 100
        if (a.isStreamMute(AudioManager.STREAM_MUSIC) && level > 0) a.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_UNMUTE, 0)
        a.setStreamVolume(AudioManager.STREAM_MUSIC, level, 0)
        refresh()
        return percent()
    }

    /** Up or Down: "Volume 55%". */
    fun step(up: Boolean): String {
        val now = if (isMuted()) 0 else percent()
        return "Volume ${set(now + if (up) 5 else -5)}%"
    }

    /** M and the mute button: "Muted", or "Sound on · 50%" (at 0% it comes back at 50%). */
    fun toggleMute(): String {
        val a = audio ?: return "Muted"
        return if (isMuted()) {
            // back to the level it had; at 0% to 50%, so the sound comes back
            val back = when {
                a.isStreamMute(AudioManager.STREAM_MUSIC) && before > 0 -> before
                percent() > 0 -> percent()
                else -> 50
            }
            "Sound on · ${set(back)}%"
        } else {
            before = percent()
            a.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_MUTE, 0)
            refresh()
            "Muted"
        }
    }
}
