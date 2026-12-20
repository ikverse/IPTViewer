// The real player: Media3 / ExoPlayer behind the Player contract. One per app, made on the
// main thread with any Context (it keeps only the application context):
//
//     val player = Media3Player(context)
//     player.preferences = TrackPreferences(audio = "Arabic", subs = "Off")   // from the settings
//     VideoSurface(player, Modifier.fillMaxSize())                            // where the video shows
//
// It plays live MPEG-TS over plain http, HLS (m3u8) and progressive MKV / MP4 with the phone's
// own decoders (MediaCodec); no extra native decoders are shipped. A dropped stream is reopened
// a few times (1, 2, 4, 8 seconds apart) before the error is reported. Errors are plain words
// from PlayerRules and never hold the address (it holds the login); nothing here logs it.
package app.iptviewer.player

import android.content.Context
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.SurfaceView
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player as ExoListenerHost
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.extractor.ts.DefaultTsPayloadReaderFactory
import androidx.media3.session.MediaSession
import java.io.ByteArrayOutputStream
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.coroutines.resume
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

@OptIn(UnstableApi::class)
class Media3Player(context: Context) : Player {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val listeners = CopyOnWriteArrayList<(PlayerEvent) -> Unit>()

    /**
     * The "Preferred audio" and "Subtitles by default" settings. Used when a stream opens
     * (the next [open]); setting it does not change the tracks of the stream playing now.
     */
    var preferences: TrackPreferences = TrackPreferences()

    private val exo: ExoPlayer

    /** Headphone and remote media buttons arrive through it (see [Buttons]). */
    private val session: MediaSession

    // the state of the stream open now; [generation] tells a late callback from an older stream
    private var generation = 0
    private var opened = false
    private var live = false
    private var loaded = false
    private var buffering = false
    private var attempts = 0
    private var durationSent: Double? = null
    private var preferencesApplied = false
    private var soundWarned = false
    private var opening: CompletableDeferred<Unit>? = null
    private var hiddenLive = false

    // the stream being opened, so it can be tried again as the other format
    private var openUrl = ""
    private var openStartMs = C.TIME_UNSET
    private var triedHls = false
    private var hlsByMemory = false

    /** Live channels came as HLS playlists this run (the provider answers ".ts" with one). */
    private var liveCameAsHls = false

    // the tracks as last listed, and where each id points in ExoPlayer's groups
    private var audio: List<Track> = emptyList()
    private var subs: List<Track> = emptyList()
    private var audioRefs: List<Pair<Tracks.Group, Int>> = emptyList()
    private var subRefs: List<Pair<Tracks.Group, Int>> = emptyList()

    private val subtitle = MutableStateFlow("")
    private val aspect = MutableStateFlow<Float?>(null)
    private val playing = MutableStateFlow(false)
    private var surfaceView: SurfaceView? = null

    /** The subtitle line on screen now ("" for none); [VideoSurface] draws it. */
    val subtitleText: StateFlow<String> = subtitle.asStateFlow()

    /** The video's width / height (pixel shape included), or null before the first frame. */
    val videoAspect: StateFlow<Float?> = aspect.asStateFlow()

    /** Whether the picture is moving now (keeps the screen on). */
    val isPlaying: StateFlow<Boolean> = playing.asStateFlow()

    init {
        val extractors = DefaultExtractorsFactory()
            // IPTV channels often start on a frame that is not marked as a key frame
            .setTsExtractorFlags(DefaultTsPayloadReaderFactory.FLAG_ALLOW_NON_IDR_KEYFRAMES)
            // lets MKV / MP4 files without a seek index still seek
            .setConstantBitrateSeekingEnabled(true)
        val http = DefaultHttpDataSource.Factory()
            .setUserAgent("IPTViewer")
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(15_000)
        val sources = DefaultMediaSourceFactory(DefaultDataSource.Factory(app, http), extractors)
            .setLoadErrorHandlingPolicy(DefaultLoadErrorHandlingPolicy(3))
        val renderers = DefaultRenderersFactory(app)
            .setEnableDecoderFallback(true)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_OFF)
        // live: start after 2 s of picture, keep 15 to 50 s ahead so a slow moment does not stall
        val load = DefaultLoadControl.Builder()
            .setBufferDurationsMs(15_000, 50_000, 2_000, 4_000)
            .build()
        exo = ExoPlayer.Builder(app, renderers, sources)
            .setLoadControl(load)
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(),
                /* handleAudioFocus = */ true,
            )
            .setHandleAudioBecomingNoisy(true) // pause when headphones are unplugged
            .build()
        exo.addListener(ExoEvents())
        session = MediaSession.Builder(app, Buttons(exo)).setId("iptviewer").build()
    }

    /**
     * What the media session sees: the player, except that its buttons (wired and Bluetooth
     * headphones, a remote's media keys) only report [PlayerEvent.Button]. The screens decide
     * what a button does, as the PC and the TV do; nothing here starts, stops or moves the
     * stream by itself.
     */
    private inner class Buttons(p: ExoPlayer) : ForwardingPlayer(p) {
        private val extra = intArrayOf(
            ExoListenerHost.COMMAND_PLAY_PAUSE,
            ExoListenerHost.COMMAND_SEEK_TO_NEXT,
            ExoListenerHost.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
            ExoListenerHost.COMMAND_SEEK_TO_PREVIOUS,
            ExoListenerHost.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        )

        override fun getAvailableCommands(): ExoListenerHost.Commands =
            super.getAvailableCommands().buildUpon().addAll(*extra).build()

        override fun isCommandAvailable(command: Int): Boolean = command in extra || super.isCommandAvailable(command)

        private fun press(b: MediaButton) {
            if (opened) send(PlayerEvent.Button(b))
        }

        override fun play() = press(MediaButton.PLAY)
        override fun pause() = press(MediaButton.PAUSE)
        override fun setPlayWhenReady(playWhenReady: Boolean) = press(if (playWhenReady) MediaButton.PLAY else MediaButton.PAUSE)
        override fun seekToNext() = press(MediaButton.NEXT)
        override fun seekToNextMediaItem() = press(MediaButton.NEXT)
        override fun seekToPrevious() = press(MediaButton.PREVIOUS)
        override fun seekToPreviousMediaItem() = press(MediaButton.PREVIOUS)

        // a button never opens, rewinds or stops the stream behind the screens' back
        override fun prepare() {}
        override fun stop() {}
        override fun seekToDefaultPosition() {}
    }

    private fun send(e: PlayerEvent) {
        for (l in listeners) l(e)
    }

    // ------------------------------------------------------------------------ opening and closing

    override suspend fun open(url: String, startSeconds: Double, live: Boolean) {
        if (opened) finish(EndReason.Stopped)
        val gen = ++generation
        opened = true
        this.live = live
        loaded = false
        buffering = false
        attempts = 0
        durationSent = null
        preferencesApplied = false
        soundWarned = false
        hiddenLive = false
        clearTracks()

        val choice = PlayerRules.choice(preferences)
        exo.trackSelectionParameters = exo.trackSelectionParameters.buildUpon()
            .clearOverrides()
            .setPreferredAudioLanguage(choice.audioLanguage)
            .setPreferredTextLanguage(choice.textLanguage)
            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, choice.subtitlesOff)
            .build()

        openUrl = url
        openStartMs = if (live) C.TIME_UNSET else (startSeconds.coerceAtLeast(0.0) * 1000).toLong()
        val asHls = PlayerRules.openAsHls(url, live, liveCameAsHls)
        triedHls = asHls
        hlsByMemory = asHls && !PlayerRules.isHls(url)
        load(asHls)

        val ready = CompletableDeferred<Unit>()
        opening = ready
        try {
            withTimeout(OPEN_TIMEOUT_MS) { ready.await() }
        } catch (e: TimeoutCancellationException) {
            if (gen == generation && opened) teardown()
            throw PlayerException(PlayerRules.TOO_SLOW)
        } catch (e: CancellationException) {
            if (gen == generation && opened) teardown()
            throw e
        } finally {
            if (opening === ready) opening = null
        }
    }

    /** Loads the stream being opened, as an HLS playlist or as a plain stream. */
    private fun load(asHls: Boolean) {
        val item = MediaItem.Builder().setUri(openUrl)
        if (asHls) item.setMimeType(MimeTypes.APPLICATION_M3U8)
        exo.setMediaItem(item.build(), openStartMs)
        exo.playWhenReady = true
        exo.prepare()
    }

    /** The stream could not be opened: [open] throws, no Ended event (it never started). */
    private fun failOpen(message: String) {
        val waiting = opening
        opening = null
        teardown()
        waiting?.completeExceptionally(PlayerException(message))
    }

    /** Ends the open stream and tells the screens why. */
    private fun finish(reason: EndReason) {
        if (!opened) return
        opening?.let {
            opening = null
            it.completeExceptionally(PlayerException("Another stream was opened instead."))
        }
        teardown()
        send(PlayerEvent.Ended(reason))
    }

    private fun teardown() {
        opened = false
        loaded = false
        buffering = false
        hiddenLive = false
        main.removeCallbacks(tick)
        main.removeCallbacks(steady)
        exo.stop()
        exo.clearMediaItems()
        clearTracks()
        subtitle.value = ""
        aspect.value = null
        playing.value = false
    }

    private fun clearTracks() {
        audio = emptyList()
        subs = emptyList()
        audioRefs = emptyList()
        subRefs = emptyList()
    }

    /** Reopens a dropped stream after a wait; reports the error once the attempts are used up. */
    private fun reconnect(errorCode: Int?) {
        if (attempts >= PlayerRules.RECONNECT_ATTEMPTS) {
            finish(EndReason.Error(errorCode?.let(PlayerRules::message) ?: PlayerRules.LIVE_STOPPED))
            return
        }
        attempts++
        if (!buffering) {
            buffering = true
            send(PlayerEvent.Buffering(true, null))
        }
        val gen = generation
        main.postDelayed({
            if (gen != generation || !opened || hiddenLive) return@postDelayed
            if (live || exo.playbackState == ExoListenerHost.STATE_ENDED) {
                // a live channel starts again from now
                exo.currentMediaItem?.let { exo.setMediaItem(it) }
            }
            exo.prepare()
        }, PlayerRules.reconnectDelayMs(attempts))
    }

    /** Ends everything; the player cannot be used afterwards. */
    fun release() {
        if (opened) finish(EndReason.Stopped)
        listeners.clear()
        session.release()
        exo.release()
    }

    // ------------------------------------------------------------------------ controls

    override fun play() {
        if (!opened) return
        if (hiddenLive) return showAgain()
        exo.play()
    }

    override fun pause() {
        if (opened) exo.pause()
    }

    override fun seekTo(seconds: Double) {
        if (!opened || live) return
        val len = duration()
        val s = if (len != null) seconds.coerceIn(0.0, len) else seconds.coerceAtLeast(0.0)
        exo.seekTo((s * 1000).toLong())
    }

    override fun seekBy(deltaSeconds: Double) = seekTo(position() + deltaSeconds)

    override fun stop() {
        finish(EndReason.Stopped)
    }

    override fun position(): Double = if (!opened) 0.0 else exo.currentPosition.coerceAtLeast(0) / 1000.0

    override fun duration(): Double? {
        if (!opened || live) return null
        val d = exo.duration
        return if (d == C.TIME_UNSET || d <= 0) null else d / 1000.0
    }

    override fun isPaused(): Boolean = opened && (hiddenLive || !exo.playWhenReady)

    override fun isOpen(): Boolean = opened

    override fun audioTracks(): List<Track> = audio

    override fun subtitleTracks(): List<Track> = subs

    override fun selectAudio(id: Int) {
        val (group, index) = audioRefs.getOrNull(id) ?: return
        exo.trackSelectionParameters = exo.trackSelectionParameters.buildUpon()
            .setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, index))
            .build()
    }

    override fun selectSubtitle(id: Int?) {
        if (!opened) return
        val builder = exo.trackSelectionParameters.buildUpon()
        if (id == null) {
            builder.clearOverridesOfType(C.TRACK_TYPE_TEXT).setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
        } else {
            val (group, index) = subRefs.getOrNull(id) ?: return
            builder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                .setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, index))
        }
        exo.trackSelectionParameters = builder.build()
        if (id == null && subtitle.value.isNotEmpty()) {
            subtitle.value = ""
            send(PlayerEvent.Subtitle(""))
        }
    }

    override fun on(listener: (PlayerEvent) -> Unit): Unsubscribe {
        listeners += listener
        return { listeners -= listener }
    }

    // ------------------------------------------------------------------------ app in the background

    /**
     * The app went to the background (not a rotation or fold). Video pauses; a live channel
     * also stops loading, so it uses no data while nobody watches. [VideoSurface] calls this.
     */
    fun onAppHidden() {
        if (!opened || hiddenLive) return
        val wasPlaying = exo.playWhenReady
        exo.pause()
        if (live && loaded && wasPlaying) {
            hiddenLive = true
            main.removeCallbacks(tick)
            exo.stop() // keeps the item; [showAgain] starts it from now
        }
    }

    /** The app is in front again: a live channel plays on from now; a film stays paused where it was. */
    fun onAppShown() {
        if (opened && hiddenLive) showAgain()
    }

    private fun showAgain() {
        hiddenLive = false
        exo.seekToDefaultPosition()
        exo.prepare()
        exo.play()
    }

    // ------------------------------------------------------------------------ the video surface

    internal fun attach(view: SurfaceView) {
        surfaceView = view
        exo.setVideoSurfaceView(view)
    }

    internal fun detach(view: SurfaceView) {
        if (surfaceView === view) surfaceView = null
        exo.clearVideoSurfaceView(view)
    }

    override suspend fun grabFrame(maxWidth: Int): ByteArray? {
        if (!opened || live || !loaded) return null
        val view = surfaceView ?: return null
        if (!view.holder.surface.isValid || view.width <= 0 || view.height <= 0) return null
        val ratio = aspect.value ?: (view.width.toFloat() / view.height)
        val w = maxWidth.coerceAtLeast(16).coerceAtMost(maxOf(view.width, 16))
        val h = (w / ratio).roundToInt().coerceAtLeast(16)
        val bitmap = try {
            Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        } catch (e: Throwable) {
            return null
        }
        val copied = suspendCancellableCoroutine { cont ->
            try {
                PixelCopy.request(view, bitmap, { result -> if (cont.isActive) cont.resume(result == PixelCopy.SUCCESS) }, main)
            } catch (e: IllegalArgumentException) {
                cont.resume(false) // the surface went away
            }
        }
        if (!copied) {
            bitmap.recycle()
            return null
        }
        return withContext(Dispatchers.Default) {
            try {
                ByteArrayOutputStream(64 * 1024).use { out ->
                    if (bitmap.compress(Bitmap.CompressFormat.JPEG, 82, out)) out.toByteArray() else null
                }
            } finally {
                bitmap.recycle()
            }
        }
    }

    // ------------------------------------------------------------------------ ExoPlayer's events

    /** Sends the position about 4 times a second while playing. */
    private val tick = object : Runnable {
        override fun run() {
            if (!opened || !loaded) return
            send(PlayerEvent.Position(position()))
            main.postDelayed(this, 250)
        }
    }

    /** After 15 s of steady playing the reconnect attempts start again from zero. */
    private val steady = Runnable { attempts = 0 }

    private fun sendDuration() {
        val d = duration() ?: return
        if (d != durationSent) {
            durationSent = d
            send(PlayerEvent.Duration(d))
        }
    }

    private inner class ExoEvents : ExoListenerHost.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            if (!opened || hiddenLive) return
            when (state) {
                ExoListenerHost.STATE_READY -> {
                    if (!loaded) {
                        loaded = true
                        // a ".ts" channel that played as a playlist: open the next ones as playlists
                        if (live && triedHls && !PlayerRules.isHls(openUrl)) liveCameAsHls = true
                        send(PlayerEvent.Loaded)
                        sendDuration()
                        send(PlayerEvent.Tracks(audio + subs))
                        send(PlayerEvent.Position(position()))
                        opening?.complete(Unit)
                        applyPreferences()
                    } else {
                        sendDuration()
                    }
                    if (buffering) {
                        buffering = false
                        send(PlayerEvent.Buffering(false, 100))
                    }
                }
                ExoListenerHost.STATE_BUFFERING -> if (loaded && !buffering) {
                    buffering = true
                    send(PlayerEvent.Buffering(true, null))
                }
                ExoListenerHost.STATE_ENDED -> when {
                    !loaded -> failOpen(PlayerRules.NOT_PLAYING)
                    // a live channel never ends on its own: the server dropped it
                    live -> reconnect(null)
                    else -> {
                        send(PlayerEvent.Position(position()))
                        finish(EndReason.Finished)
                    }
                }
                else -> Unit
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            if (!opened) return
            val code = error.errorCode
            if (!loaded && PlayerRules.retryAsHls(code, triedHls)) {
                triedHls = true
                load(asHls = true)
                return
            }
            if (!loaded && PlayerRules.retryAsPlain(code, hlsByMemory)) {
                hlsByMemory = false
                liveCameAsHls = false
                load(asHls = false)
                return
            }
            when {
                !loaded -> failOpen(PlayerRules.message(code))
                PlayerRules.worthReconnecting(code, live) -> reconnect(code)
                else -> finish(EndReason.Error(PlayerRules.message(code)))
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (opened && loaded && !hiddenLive) send(PlayerEvent.Paused(!playWhenReady))
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            playing.value = opened && isPlaying
            main.removeCallbacks(tick)
            main.removeCallbacks(steady)
            if (opened && isPlaying) {
                main.post(tick)
                main.postDelayed(steady, 15_000)
            }
        }

        override fun onPositionDiscontinuity(
            oldPosition: ExoListenerHost.PositionInfo,
            newPosition: ExoListenerHost.PositionInfo,
            reason: Int,
        ) {
            if (opened && loaded && (reason == ExoListenerHost.DISCONTINUITY_REASON_SEEK || reason == ExoListenerHost.DISCONTINUITY_REASON_SEEK_ADJUSTMENT)) {
                send(PlayerEvent.Position(position()))
            }
        }

        override fun onTimelineChanged(timeline: androidx.media3.common.Timeline, reason: Int) {
            if (opened && loaded) sendDuration()
        }

        override fun onVideoSizeChanged(videoSize: VideoSize) {
            if (!opened) return
            if (videoSize.width > 0 && videoSize.height > 0) {
                aspect.value = videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height
            }
        }

        override fun onCues(cueGroup: CueGroup) {
            if (!opened) return
            val text = PlayerRules.cueText(cueGroup.cues.mapNotNull { it.text?.toString() })
            if (text != subtitle.value) {
                subtitle.value = text
                send(PlayerEvent.Subtitle(text))
            }
        }

        override fun onTracksChanged(tracks: Tracks) {
            if (!opened) return
            readTracks(tracks)
        }
    }

    private fun readTracks(tracks: Tracks) {
        val audioRaw = mutableListOf<RawTrack>()
        val subsRaw = mutableListOf<RawTrack>()
        val aRefs = mutableListOf<Pair<Tracks.Group, Int>>()
        val sRefs = mutableListOf<Pair<Tracks.Group, Int>>()
        val unplayableVideo = mutableListOf<String?>()
        val unplayableAudio = mutableListOf<String?>()
        var hasVideo = false
        var videoPlays = false
        var hasAudio = false

        for (group in tracks.groups) {
            for (i in 0 until group.length) {
                val f = group.getTrackFormat(i)
                // tracks the phone could try, even beyond what its decoder promises
                val plays = group.isTrackSupported(i, /* allowExceedsCapabilities = */ true)
                val mime = f.sampleMimeType
                when (group.type) {
                    C.TRACK_TYPE_VIDEO -> {
                        hasVideo = true
                        if (plays) videoPlays = true else unplayableVideo += mime
                    }
                    C.TRACK_TYPE_AUDIO -> {
                        hasAudio = true
                        if (!plays) {
                            unplayableAudio += mime
                            continue
                        }
                        aRefs += group to i
                        audioRaw += RawTrack(audioRaw.size, TrackKind.AUDIO, f.language, f.label, TrackNames.codecName(mime), group.isTrackSelected(i))
                    }
                    C.TRACK_TYPE_TEXT -> {
                        // picture subtitles cannot be drawn in the app's font: they are not offered
                        if (!plays || PlayerRules.isPictureSubtitle(mime)) continue
                        sRefs += group to i
                        subsRaw += RawTrack(subsRaw.size, TrackKind.SUBTITLE, f.language, f.label, TrackNames.codecName(mime), group.isTrackSelected(i))
                    }
                }
            }
        }

        if (hasVideo && !videoPlays) {
            val message = PlayerRules.cannotShowPicture(unplayableVideo.firstNotNullOfOrNull(TrackNames::codecName))
            if (!loaded) failOpen(message) else finish(EndReason.Error(message))
            return
        }
        if (hasAudio && audioRaw.isEmpty() && !soundWarned) {
            soundWarned = true
            val message = PlayerRules.cannotPlaySound(unplayableAudio.firstNotNullOfOrNull(TrackNames::codecName))
            if (loaded) send(PlayerEvent.Error(message)) else main.post { if (opened && loaded) send(PlayerEvent.Error(message)) }
        }

        audio = TrackNames.label(audioRaw)
        subs = TrackNames.label(subsRaw)
        audioRefs = aRefs
        subRefs = sRefs
        if (loaded) {
            send(PlayerEvent.Tracks(audio + subs))
            applyPreferences()
        }
    }

    /**
     * Once per stream, after the first tracks are known: the settings' language where the
     * track selector could not tell it from the language code (for example only a title says
     * "Arabic"), and subtitles in the chosen language or off.
     */
    private fun applyPreferences() {
        if (preferencesApplied || (audio.isEmpty() && subs.isEmpty())) return
        preferencesApplied = true
        PlayerRules.pickAudio(audio, preferences)?.let(::selectAudio)
        val wantSub = PlayerRules.pickSubtitle(subs, preferences)
        val hasSub = subs.firstOrNull { it.selected }?.id
        if (wantSub != hasSub) selectSubtitle(wantSub)
    }

    companion object {
        /** How long [open] waits for the first picture before giving up. */
        const val OPEN_TIMEOUT_MS = 45_000L
    }
}
