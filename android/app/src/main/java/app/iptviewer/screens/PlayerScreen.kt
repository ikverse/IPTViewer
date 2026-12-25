// The player overlay, as in the PC app: Back alone at the top left with the title on its own
// line under it; the time bar (none on live channels); −10s / Play-Pause / +10s with the PC's
// icons, Quality, Episodes and Next episode (series) or Previous channel / Channels / Next
// channel / Favourite (live), and Settings at the right end; a full-width Skip button when the
// brain offers one. The controls hide after 4 s of playing; a tap brings them back. Back leaves
// at once, even while they are hidden. Half-folded (tabletop), the video sits above the fold
// and the controls below it. The video itself is a slot (Services.videoSurface).
package app.iptviewer.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import app.iptviewer.playback.PlayerWords
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.playback.DeviceVolume
import app.iptviewer.playback.PlayerKey
import app.iptviewer.playback.PlayerKeys
import androidx.compose.ui.platform.LocalContext
import app.iptviewer.core.SkipOffer
import app.iptviewer.playback.EpisodeLine
import app.iptviewer.playback.Panel
import app.iptviewer.playback.PlayerModel
import app.iptviewer.playback.clock
import app.iptviewer.services.PlayKind
import app.iptviewer.services.PlayRequest
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W600
import app.iptviewer.ui.components.Cta
import app.iptviewer.ui.components.LiveBadge
import app.iptviewer.ui.components.OptionItem
import app.iptviewer.ui.components.PanelTop
import app.iptviewer.ui.components.ProgressBar
import app.iptviewer.ui.components.Sheet
import app.iptviewer.ui.components.SheetHead
import app.iptviewer.ui.components.SlimButton
import app.iptviewer.ui.components.Spinner
import app.iptviewer.ui.focus.FocusFirst
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalWindow
import kotlinx.coroutines.delay
import kotlin.math.abs

private const val HIDE_MS = 4_000L

@Composable
fun PlayerScreen(app: AppState, request: PlayRequest) {
    val scope = rememberCoroutineScope()
    val model = remember { PlayerModel(app, scope) }
    DisposableEffect(Unit) {
        app.player = model
        model.attach()
        model.start(request)
        onDispose {
            if (app.player === model) app.player = null
            model.leave()
        }
    }
    PlayerView(app, model)
}

/** The overlay over a model (the pictures draw it straight from a model in a known state). */
@Composable
fun PlayerView(app: AppState, model: PlayerModel) {
    val window = LocalWindow.current
    val tabletop = window.posture.tabletop
    // the 4 s clock: restarts with every touch; tabletop keeps the controls (they cover nothing)
    LaunchedEffect(model.touched, model.paused, model.panel, model.error, model.controls, tabletop) {
        if (!model.controls || tabletop) return@LaunchedEffect
        delay(HIDE_MS)
        model.hideIfIdle()
    }
    // Back: a panel first, else leave the player at once (also while the controls are hidden)
    BackHandler { if (!model.panelBack()) model.exit() }

    val context = LocalContext.current
    val volume = remember { DeviceVolume(context) }
    // the phone's own volume keys may have moved the level while the controls were away
    LaunchedEffect(model.controls) { if (model.controls) volume.refresh() }
    // the PC's keys (a keyboard attached), and the remote's media keys
    val keys = Modifier.onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        if (e.key == Key.Back) return@onPreviewKeyEvent false
        val hidden = !model.controls
        val p = model.info
        val a = PlayerKeys.action(e.key, model.live, p?.seriesId != null, hidden && model.panel == null, model.panel != null)
        if (a == null) { model.touch(); return@onPreviewKeyEvent false }
        when (a) {
            PlayerKey.Pause -> model.togglePause()
            is PlayerKey.Seek -> model.seekBy(if (a.forward) 10.0 else -10.0)
            is PlayerKey.Zap -> model.zap(a.step)
            is PlayerKey.Volume -> app.showToast(volume.step(a.up))
            PlayerKey.Mute -> app.showToast(volume.toggleMute())
            PlayerKey.FullScreen -> if (app.windowControl.available) {
                app.windowControl.toggle()
                app.showToast("Full screen")
            }
            PlayerKey.Tracks -> model.open(Panel.TRACKS)
            PlayerKey.Channels -> model.open(Panel.CHANNELS)
            PlayerKey.NextEpisode -> model.nextEpisode()
            is PlayerKey.Skip -> model.skipKey(a.intro)
            is PlayerKey.Jump -> model.jump(a.tenths, hidden)
            PlayerKey.Escape -> if (!app.windowControl.leave() && !model.panelBack()) model.exit()
            PlayerKey.Back -> if (!model.panelBack()) model.exit()
            PlayerKey.Show -> model.showControls()
            is PlayerKey.Media -> model.mediaButton(a.button)
        }
        true
    }

    // one video for the model's life: moving between the full window and the top half of a
    // half-folded screen keeps the same surface (the player keeps playing without a new one)
    val video = remember(model) { movableContentOf { Box(Modifier.fillMaxSize()) { Video(model, app); PlayFlash(model) } } }

    Box(Modifier.fillMaxSize().background(Color.Black).then(keys)) {
        val gap = window.posture.horizontalGap
        if (tabletop && gap != null) {
            val d = LocalDensity.current
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.fillMaxWidth().height(with(d) { gap.top.toDp() })) { video() }
                Spacer(Modifier.height(with(d) { gap.height.toDp() }))
                Column(Modifier.fillMaxWidth().weight(1f).background(Cinema.Ground).windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 24.dp, vertical = 12.dp)) {
                    TopInfo(app, model, compact = true)
                    Spacer(Modifier.weight(1f))
                    BottomControls(model, volume)
                }
            }
        } else {
            video()
            AnimatedVisibility(model.controls, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.fillMaxSize()) {
                Box(Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxWidth().height(220.dp).background(Brush.verticalGradient(listOf(Color(0xCC0B0B0F), Color(0x000B0B0F)))))
                    Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(280.dp).background(Brush.verticalGradient(listOf(Color(0x000B0B0F), Color(0xE60B0B0F)))))
                    val side = if (window.wide) 40.dp else 16.dp
                    Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(start = side, end = side, top = 12.dp, bottom = 16.dp)) {
                        TopInfo(app, model, compact = false)
                        Spacer(Modifier.weight(1f))
                        BottomControls(model, volume)
                    }
                }
            }
        }
        // half-folded, the error and the panels stay below the fold with the controls
        val below = if (tabletop && gap != null) Modifier.padding(top = with(LocalDensity.current) { gap.bottom.toDp() }) else Modifier
        Box(Modifier.fillMaxSize().then(below)) {
            model.error?.let { ErrorBox(app, model, it) }
            if (model.panel != null) PanelView(model, window.wide)
        }
    }
}

/** The video slot, or the stand-in picture while there is none; taps show and hide the controls, vertical swipes change channel. */
@Composable
private fun BoxScope.Video(model: PlayerModel, app: AppState) {
    val p = model.info
    val surface = app.services.videoSurface
    val swipe = with(LocalDensity.current) { 80.dp.toPx() }
    Box(
        Modifier.fillMaxSize()
            .pointerInput(Unit) {
                // a mouse moved over the video shows the controls, as on the PC
                awaitPointerEventScope {
                    while (true) {
                        val e = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                        if (e.type == androidx.compose.ui.input.pointer.PointerEventType.Move && e.changes.any { it.type == androidx.compose.ui.input.pointer.PointerType.Mouse }) model.showControls()
                    }
                }
            }
            .pointerInput(Unit) { detectTapGestures(onTap = { model.toggleControls() }, onDoubleTap = { o -> model.seekBy(if (o.x > size.width / 2) 10.0 else -10.0) }) }
            .pointerInput(model.live) {
                if (!model.live) return@pointerInput
                var dy = 0f
                detectVerticalDragGestures(
                    onDragStart = { dy = 0f },
                    onDragEnd = { if (abs(dy) > swipe) model.zap(if (dy < 0) 1 else -1) },
                ) { _, d -> dy += d }
            },
    ) {
        if (surface != null) {
            surface(Modifier.fillMaxSize())
        } else if (p != null) {
            // the stand-in (no video surface yet): the title's colour and its name, as the PC's stand-in
            Box(
                Modifier.fillMaxSize().background(Brush.linearGradient(listOf(Cinema.parse(p.colour), Color(0xFF1B2433), Cinema.Ground))),
                contentAlignment = Alignment.Center,
            ) {
                T(p.videoTitle, Type.Hero.copy(fontSize = 44.sp, lineHeight = 50.sp, color = Color(0x33F4F2EE)), Modifier.padding(24.dp), maxLines = 2, align = TextAlign.Center)
            }
        }
        if (model.buffering && model.error == null) Spinner(Modifier.align(Alignment.Center), 48.dp)
        if (model.subtitle.isNotEmpty()) {
            T(
                model.subtitle,
                Type.Body.copy(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = W600),
                Modifier.align(Alignment.BottomCenter).padding(bottom = if (model.controls) 170.dp else 40.dp, start = 24.dp, end = 24.dp)
                    .clip(RoundedCornerShape(6.dp)).background(Color(0xB30B0B0F)).padding(horizontal = 12.dp, vertical = 6.dp),
                align = TextAlign.Center,
            )
        }
    }
}

/** Back alone on the top row; the kicker and the title on their own lines under it. */
@Composable
private fun TopInfo(app: AppState, model: PlayerModel, compact: Boolean) {
    val p = model.info
    SlimButton("Back", Ic.Back, { model.exit() })
    if (p == null) return
    Row(Modifier.padding(top = if (compact) 10.dp else 22.dp), verticalAlignment = Alignment.CenterVertically) {
        if (p.live) LiveBadge()
        T(p.kicker, Type.Meta.copy(color = Cinema.Soft), maxLines = 1)
    }
    T(p.title, Type.Title.copy(fontSize = if (compact) 22.sp else 28.sp, lineHeight = if (compact) 28.sp else 34.sp), Modifier.padding(top = 2.dp), maxLines = 2)
}

/** Skip, the time bar and the buttons. */
@Composable
private fun ColumnScope.BottomControls(model: PlayerModel, volume: DeviceVolume) {
    val p = model.info ?: return
    val play = remember { FocusRequester() }
    model.offer?.let { o ->
        Pressable(
            onClick = { model.skip() },
            modifier = Modifier.fillMaxWidth().padding(bottom = 14.dp).height(46.dp),
            shape = RoundedCornerShape(9.dp),
            base = Cinema.Coral,
            look = FocusLook.Cta,
            contentAlignment = Alignment.Center,
        ) { look ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val c = if (look.focused) Cinema.FocusText else Cinema.OnCoral
                T(o.label, Type.ButtonStrong, color = c, maxLines = 1)
                if (o is SkipOffer.Next && o.next != null) Icon(Ic.Next, c, 18.dp)
            }
        }
    }
    if (!p.live) TimeBar(model)
    FlowRow(
        Modifier.fillMaxWidth().padding(top = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (p.live) {
            PBtn("Previous channel", Ic.Prev, { model.zap(-1) })
            PBtn("Channels", Ic.List, { model.open(Panel.CHANNELS) }, focus = play)
            PBtn("Next channel", Ic.Next, { model.zap(1) }, after = true)
            if (p.versions.size > 1) PBtn("Quality", Ic.Layers, { model.open(Panel.QUALITY) })
            val fav = p.channel?.fav == true
            PBtn(if (fav) "Favourite" else "Add to favourites", if (fav) Ic.StarOn else Ic.Star, { model.toggleFavourite() })
        } else {
            PBtn("−10s", Ic.Rewind, { model.seekBy(-10.0) })
            PBtn(if (model.paused) "Play" else "Pause", if (model.paused) Ic.Play else Ic.Pause, { model.togglePause() }, focus = play)
            PBtn("+10s", Ic.Forward, { model.seekBy(10.0) })
            if (p.versions.size > 1) PBtn("Quality", Ic.Layers, { model.open(Panel.QUALITY) })
            if (p.seriesId != null) {
                PBtn("Episodes", Ic.List, { model.open(Panel.EPISODES) })
                PBtn("Next episode", Ic.Next, { model.nextEpisode() }, after = true)
            }
        }
        // Settings stays at the right end; the mute button and the volume bar before it, as on the PC
        Spacer(Modifier.weight(1f))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PIconBtn(if (volume.muted) "Unmute" else "Mute", if (volume.muted || volume.shown <= 0) Ic.Muted else Ic.Volume) {
                model.touch()
                model.say(volume.toggleMute())
            }
            VolumeBar(volume.shown) { model.touch(); volume.set(it) }
            PBtn("Settings", Ic.Gear, { model.open(Panel.SETTINGS) })
        }
    }
    FocusFirst(play, p.titleId)
}

/** A player button (.pbtn): 44 dp glass, icon and label. */
@Composable
private fun PBtn(label: String, ic: Ic, onClick: () -> Unit, after: Boolean = false, focus: FocusRequester? = null) {
    Pressable(onClick = onClick, modifier = Modifier.height(44.dp), shape = RoundedCornerShape(9.dp), base = Cinema.Glass, look = FocusLook.Fill, focusRequester = focus) { look ->
        Row(Modifier.fillMaxHeight().padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (!after) Icon(ic, look.text(), 16.dp)
            T(label, Type.Button, color = look.text(), maxLines = 1)
            if (after) Icon(ic, look.text(), 16.dp)
        }
    }
}

/**
 * The time bar, as the PC's: a tap jumps there; a drag moves a handle with a bubble over it
 * showing the time, and jumps when the finger lets go.
 */
@Composable
private fun TimeBar(model: PlayerModel) {
    val len = model.len
    var dragX by remember { mutableStateOf<Float?>(null) }
    var width by remember { mutableIntStateOf(1) }
    val d = LocalDensity.current
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        T(clock(model.pos), Type.Small.copy(color = Cinema.Soft), maxLines = 1)
        Box(
            Modifier.weight(1f).height(36.dp)
                .onSizeChanged { width = it.width }
                .pointerInput(len) { detectTapGestures { o -> model.seekTo(PlayerWords.fraction(o.x, size.width.toFloat())) } }
                .pointerInput(len) {
                    detectHorizontalDragGestures(
                        onDragStart = { o -> dragX = o.x; model.touch() },
                        onDragEnd = { dragX?.let { model.seekTo(PlayerWords.fraction(it, size.width.toFloat())) }; dragX = null },
                        onDragCancel = { dragX = null },
                    ) { change, dx -> dragX = ((dragX ?: change.position.x) + dx).coerceIn(0f, size.width.toFloat()); model.touch() }
                },
            contentAlignment = Alignment.CenterStart,
        ) {
            val x = dragX
            val f = if (x != null) PlayerWords.fraction(x, width.toFloat()) else if (len > 0) (model.pos / len).toFloat() else 0f
            ProgressBar(f * 100.0, height = 4.dp)
            if (x != null) {
                // the handle, and the time it would jump to
                val px = with(d) { (f * width).toDp() }
                Box(Modifier.offset(x = px - 9.dp).size(18.dp).clip(CircleShape).background(Cinema.Text))
                T(
                    clock(PlayerWords.secondsAt(f, len)), Type.BodyStrong.copy(fontWeight = W600),
                    Modifier.offset(x = (px - 30.dp).coerceAtLeast(0.dp), y = (-36).dp)
                        .clip(RoundedCornerShape(8.dp)).background(Cinema.Surface).padding(horizontal = 10.dp, vertical = 5.dp),
                    maxLines = 1,
                )
            }
        }
        T(if (len > 0) clock(len) else "", Type.Small.copy(color = Cinema.Soft), maxLines = 1)
    }
}

/** An icon-only player button (the PC's mute button): 44 dp glass. */
@Composable
private fun PIconBtn(label: String, ic: Ic, onClick: () -> Unit) {
    Pressable(onClick = onClick, modifier = Modifier.size(44.dp).semantics { contentDescription = label }, shape = RoundedCornerShape(9.dp), base = Cinema.Glass, look = FocusLook.Fill, contentAlignment = Alignment.Center) { look ->
        Icon(ic, look.text(), 20.dp)
    }
}

/** The volume bar (the PC's): 120 dp wide, a tap or a drag sets the level; Left and Right move 5%. */
@Composable
private fun VolumeBar(pct: Int, onSet: (Int) -> Unit) {
    var dragging by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    val w = 120.dp
    Box(
        Modifier.width(w).height(44.dp)
            .onFocusChanged { focused = it.isFocused }
            .focusable()
            .onPreviewKeyEvent { e ->
                if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                when (e.key) {
                    Key.DirectionLeft -> { onSet(pct - 5); true }
                    Key.DirectionRight -> { onSet(pct + 5); true }
                    else -> false
                }
            }
            .pointerInput(Unit) { detectTapGestures { o -> onSet((PlayerWords.fraction(o.x, size.width.toFloat()) * 100).toInt()) } }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(onDragStart = { dragging = true }, onDragEnd = { dragging = false }, onDragCancel = { dragging = false }) { change, _ ->
                    onSet((PlayerWords.fraction(change.position.x, size.width.toFloat()) * 100).toInt())
                }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        ProgressBar(pct.toDouble(), height = 6.dp, track = Color(0x40FFFFFF), shape = RoundedCornerShape(3.dp))
        if (dragging || focused) {
            Box(
                Modifier.offset(x = w * (pct.coerceIn(0, 100) / 100f) - 10.dp).size(20.dp).clip(CircleShape).background(Cinema.Text)
                    .then(if (focused) Modifier.border(4.dp, Cinema.Coral, CircleShape) else Modifier),
            )
        }
    }
}

/** The play or pause sign in the middle of the picture, for a moment at each play or pause (the PC's PlayFlash). */
@Composable
private fun BoxScope.PlayFlash(model: PlayerModel) {
    var on by remember { mutableStateOf(false) }
    val first = remember { model.flash }
    LaunchedEffect(model.flash) {
        if (model.flash == first) return@LaunchedEffect
        on = true
        delay(450)
        on = false
    }
    val alpha by animateFloatAsState(if (on) 1f else 0f, tween(if (on) 80 else 300), label = "flash")
    if (alpha > 0f) {
        Box(
            Modifier.align(Alignment.Center).size(96.dp).graphicsLayer { this.alpha = alpha }.clip(CircleShape).background(Color(0x9E0B0B0F)),
            contentAlignment = Alignment.Center,
        ) { Icon(if (model.paused) Ic.Pause else Ic.Play, Cinema.Text, 40.dp) }
    }
}

/** "This stream isn't playing": Try again, Try another version, Back. */
@Composable
private fun ErrorBox(app: AppState, model: PlayerModel, title: String) {
    val p = model.info
    val first = remember { FocusRequester() }
    Box(Modifier.fillMaxSize().background(Color(0xD90B0B0F)).pointerInput(Unit) { detectTapGestures { } }, contentAlignment = Alignment.Center) {
        Column(Modifier.widthIn(max = 560.dp).padding(24.dp)) {
            T(title, Type.AuthTitle, maxLines = 2)
            T(if (model.why.isEmpty()) "${p?.title ?: ""} · the provider did not answer." else p?.title ?: "", Type.Paragraph, Modifier.padding(top = 8.dp), maxLines = 3)
            // the player's own reason (not in the mockup)
            if (model.why.isNotEmpty()) T(model.why, Type.Sub, Modifier.padding(top = 4.dp), maxLines = 3)
            FlowRow(Modifier.padding(top = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Cta("Try again", { model.tryAgain() }, primary = true, focusRequester = first)
                if (p != null && p.request.kind != PlayKind.EPISODE && p.versions.size > 1) Cta("Try another version", { model.tryAnother() })
                Cta("Back", { model.exit() })
            }
        }
    }
    FocusFirst(first)
}

/** Channels, Episodes, Quality, Settings, Audio and subtitles: a sheet on a narrow window, a side panel on a wide one. */
@Composable
private fun PanelView(model: PlayerModel, wide: Boolean) {
    val p = model.info ?: return
    val panel = model.panel ?: return
    val back = remember { FocusRequester() }
    Sheet(onDismiss = { model.closePanel() }, wide = wide, panelWidth = 420.dp) {
        when (panel) {
            Panel.CHANNELS -> {
                PanelTop(p.shelf ?: "Channels", { model.panelBack() }, back)
                for (c in model.channels) {
                    OptionItem(c.name, { if (c.id != p.titleId) model.start(p.request.copy(id = c.id, version = 0)) else model.closePanel() }, on = c.id == p.titleId, num = c.num.toString(), side = if (c.id == p.titleId) "Playing" else "")
                }
            }
            Panel.EPISODES -> {
                PanelTop("Season ${p.season}", { model.panelBack() }, back)
                if (model.episodes.isEmpty()) T("The episode list has not arrived yet.", Type.Paragraph, Modifier.padding(12.dp))
                for (l in model.episodes) when (l) {
                    is EpisodeLine.Head -> SheetHead(l.title)
                    is EpisodeLine.Ep -> OptionItem(
                        l.row.title,
                        { if (!l.playing) model.start(p.request.copy(id = l.row.key)) else model.closePanel() },
                        on = l.playing, num = l.row.num.toString(), side = if (l.playing) "Playing" else l.row.state,
                    )
                }
            }
            Panel.QUALITY -> {
                PanelTop("Quality", { model.panelBack() }, back)
                p.versions.forEachIndexed { i, v -> OptionItem(v, { model.chooseVersion(i) }, on = i == p.version, side = if (i == p.version) "Selected" else "") }
            }
            Panel.SETTINGS -> {
                PanelTop("Settings", { model.panelBack() }, back)
                OptionItem("Audio and subtitles", { model.open(Panel.TRACKS) })
                if (!p.live) {
                    if (p.seriesId != null) OptionItem(if (model.markStart == null) "Mark intro" else "Mark intro end", { model.markIntro() }, side = model.markStart?.let { "From ${clock(it)}" } ?: "")
                    OptionItem("Mark outro", { model.markOutro() })
                    if (model.hasMarks) OptionItem("Clear marks", { model.clearMarks() })
                }
            }
            Panel.TRACKS -> {
                PanelTop("Audio", { model.panelBack() }, back)
                val on = model.audio.firstOrNull { it.selected }
                for (a in model.audio) OptionItem(a.label, { model.selectAudio(a) }, on = a == on, side = if (a == on) "Selected" else "")
                SheetHead("Subtitles")
                val sub = model.subs.firstOrNull { it.selected }
                OptionItem("Off", { model.selectSubtitle(null) }, on = sub == null, side = if (sub == null) "Selected" else "")
                for (s in model.subs) OptionItem(s.label, { model.selectSubtitle(s) }, on = s == sub, side = if (s == sub) "Selected" else "")
            }
        }
    }
}
