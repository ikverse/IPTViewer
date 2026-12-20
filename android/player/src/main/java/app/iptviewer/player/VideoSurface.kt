// Where the video shows: a Compose piece the player screen places anywhere and at any size.
// The player keeps playing while this moves, resizes, or is taken away and put back (fold,
// unfold, rotation, the full window or the top half of a half-folded screen): ExoPlayer only
// switches to the new surface. To move it without even a new surface, the screen can keep it
// in a `movableContentOf`.
package app.iptviewer.player

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

/** How subtitle lines are drawn over the video. */
data class SubtitleStyle(
    /** the app's font (the Cinema theme's) */
    val fontFamily: FontFamily = FontFamily.Default,
    val fontWeight: FontWeight = FontWeight.Medium,
    val color: Color = Color.White,
    /** 1 for Medium; the Text size setting can pass 0.85 (Small) or 1.2 (Large) */
    val scale: Float = 1f,
)

/**
 * Shows [player]'s video, letterboxed in black to its own shape, with the subtitle line drawn
 * in [subtitles]'s style (null: the screen draws [PlayerEvent.Subtitle] itself). While it is
 * shown it also pauses the video when the app goes to the background (see
 * [Media3Player.onAppHidden]); turning or folding the phone does not count as that.
 */
@Composable
fun VideoSurface(
    player: Media3Player,
    modifier: Modifier = Modifier,
    subtitles: SubtitleStyle? = SubtitleStyle(),
) {
    val aspect by player.videoAspect.collectAsState()
    val playing by player.isPlaying.collectAsState()
    val line by player.subtitleText.collectAsState()

    Box(modifier.background(Color.Black).clipToBounds(), contentAlignment = Alignment.Center) {
        val area = aspect?.let { Modifier.aspectRatio(it) } ?: Modifier.fillMaxSize()
        BoxWithConstraints(area) {
            AndroidView(
                factory = { ctx -> SurfaceView(ctx).also(player::attach) },
                modifier = Modifier.fillMaxSize(),
                update = { it.keepScreenOn = playing },
                onRelease = player::detach,
            )
            if (subtitles != null && line.isNotEmpty()) {
                // about 1/18 of the picture's height, as TVs draw them, within readable limits
                val size = with(LocalDensity.current) { (maxHeight / 18f).toSp() } * subtitles.scale
                val minSize = with(LocalDensity.current) { 13.dp.toSp() }
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(start = maxWidth * 0.06f, end = maxWidth * 0.06f, bottom = maxHeight * 0.06f),
                    contentAlignment = Alignment.BottomCenter,
                ) {
                    BasicText(
                        text = line,
                        modifier = Modifier.wrapLine(),
                        style = TextStyle(
                            color = subtitles.color,
                            fontFamily = subtitles.fontFamily,
                            fontWeight = subtitles.fontWeight,
                            fontSize = if (size < minSize) minSize else size,
                            textAlign = TextAlign.Center,
                            shadow = Shadow(Color.Black, Offset(0f, 2f), blurRadius = 6f),
                        ),
                    )
                }
            }
        }
    }

    // pause when the app goes to the background, not when the phone is turned or folded
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val activity = LocalContext.current.findActivity()
    DisposableEffect(lifecycle, player) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_STOP -> if (activity?.isChangingConfigurations != true) player.onAppHidden()
                Lifecycle.Event.ON_START -> player.onAppShown()
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
}

/** A dark band behind the line so it reads over a bright picture. */
private fun Modifier.wrapLine(): Modifier =
    this.background(Color.Black.copy(alpha = 0.45f), RoundedCornerShape(6.dp)).padding(horizontal = 10.dp, vertical = 4.dp)

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}
