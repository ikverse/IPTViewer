// The Home banner's turning, as the PC has it (pc/crates/ui/src/controller.rs, hero_step and
// the HeroTick): it turns every 8 s, but not while one of its buttons is highlighted (the
// keys' focus, or the mouse over it) or a menu is open; Left on Play and Right on Add to my
// list turn it by hand, the highlight staying on the same button of the next movie.
package app.iptviewer.ui.components

import androidx.compose.foundation.pager.PagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import app.iptviewer.AppState
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

enum class BannerButton { PLAY, INFO, LIST }

object BannerRules {
    const val TURN_MS = 8_000L

    /** The 8-second turn waits while any of these hold. */
    fun paused(count: Int, held: Boolean, menuOpen: Boolean, dragged: Boolean): Boolean =
        count < 2 || held || menuOpen || dragged

    /** Left on Play or Right on Add to my list: the movie to turn to; null: the key moves the focus as usual. */
    fun turn(page: Int, count: Int, left: Boolean, button: BannerButton): Int? = when {
        count < 2 -> null
        left && button == BannerButton.PLAY -> (page - 1 + count) % count
        !left && button == BannerButton.LIST -> (page + 1) % count
        else -> null
    }
}

/** What the banner's buttons tell its turning: which are highlighted, which to highlight after a turn. */
@Stable
class BannerState {
    private val holders = mutableStateMapOf<String, Boolean>()
    val held: Boolean get() = holders.values.any { it }

    /** after a turn by hand: the button of the new movie to put the focus on */
    var refocus by mutableStateOf<BannerButton?>(null)

    fun hold(who: String, on: Boolean) {
        if (on) holders[who] = true else holders.remove(who)
    }
}

/** Any menu or question over Home. */
fun AppState.menuOpen(): Boolean = tileMenu != null || channelMenu != null || profileOpen || confirm != null

/** Turns the banner every 8 s, unless [BannerRules.paused]. */
@Composable
fun BannerTurning(app: AppState, pager: PagerState, state: BannerState, count: Int, dragged: Boolean) {
    val stop = BannerRules.paused(count, state.held, app.menuOpen(), dragged)
    // a turn by hand (or a hold just ended) starts the 8 seconds again
    LaunchedEffect(count, stop, pager.settledPage) {
        if (stop) return@LaunchedEffect
        delay(BannerRules.TURN_MS)
        pager.animateScrollToPage((pager.currentPage + 1) % count)
    }
}

/**
 * On a banner button: reports its highlight (focus with the keys, or the mouse over it), and
 * turns the banner from its ends with Left and Right.
 */
@Composable
fun Modifier.bannerButton(state: BannerState, pager: PagerState, page: Int, count: Int, button: BannerButton): Modifier {
    val scope = rememberCoroutineScope()
    val who = "$page:${button.name}"
    return this
        .onFocusChanged { state.hold("f:$who", it.isFocused) }
        .pointerInput(who) {
            awaitPointerEventScope {
                while (true) {
                    val e = awaitPointerEvent()
                    if (e.changes.none { it.type == PointerType.Mouse }) continue
                    when (e.type) {
                        PointerEventType.Enter, PointerEventType.Move -> state.hold("h:$who", true)
                        PointerEventType.Exit -> state.hold("h:$who", false)
                    }
                }
            }
        }
        .onPreviewKeyEvent { e ->
            if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            val left = when (e.key) {
                Key.DirectionLeft -> true
                Key.DirectionRight -> false
                else -> return@onPreviewKeyEvent false
            }
            val to = BannerRules.turn(page, count, left, button) ?: return@onPreviewKeyEvent false
            state.refocus = button
            state.hold("f:$who", false)
            scope.launch { pager.animateScrollToPage(to) }
            true
        }
}

/** On each banner page: once it is the one on screen after a turn by hand, the same button takes the focus. */
@Composable
fun BannerRefocus(state: BannerState, pager: PagerState, page: Int, requesters: Map<BannerButton, FocusRequester>) {
    LaunchedEffect(page) {
        snapshotFlow { pager.settledPage == page && state.refocus != null }.collect { now ->
            if (!now) return@collect
            val b = state.refocus ?: return@collect
            withFrameNanos { }
            runCatching { requesters[b]?.requestFocus() }
            state.refocus = null
        }
    }
}
