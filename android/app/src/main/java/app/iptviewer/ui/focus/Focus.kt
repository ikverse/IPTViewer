// Touch, keyboard and remote on the same controls. With touch nothing shows focus (as in the
// phone mockup); with a keyboard, a D-pad or a remote the big-screen focus style shows
// (mockup/styles.css): list-like controls fill white with dark text, buttons fill white with
// the coral ring, posters grow a little with a white ring. Arrows move between controls (the
// toolkit's own two-dimensional search), Enter / OK presses, Back / Esc goes back. The Google
// TV round reuses this file as it is.
package app.iptviewer.ui.focus

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.staticCompositionLocalOf
import android.content.res.Configuration
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.iptviewer.ui.Cinema

/** How a control shows that it has the keyboard / remote focus. */
enum class FocusLook {
    /** list rows, tabs, options, player buttons: white fill, dark text */
    Fill,

    /** the big buttons: white fill, dark text, coral ring around */
    Cta,

    /** posters and wide tiles: the tile draws its own white ring */
    Tile,

    /** small round icon buttons: a white ring */
    Ring,
}

/**
 * Pictures and tests can force the focus style on (true) or off (false); null follows the
 * device: shown only while a keyboard, D-pad or remote is in use.
 */
val LocalForceKeyboard = staticCompositionLocalOf<Boolean?> { null }

/** True while a keyboard, D-pad or remote is driving the screen. */
@Composable
fun keyboardMode(): Boolean {
    val forced = LocalForceKeyboard.current
    if (forced != null) return forced
    return LocalInputModeManager.current.inputMode == InputMode.Keyboard
}

/**
 * True while the last pointer on the screen was a mouse or touchpad (tablets with a mouse,
 * Samsung DeX, Chromebooks): hover highlights controls, and the tile buttons show only on the
 * highlighted tile, as on the PC. A touch turns it off again.
 */
val LocalMouse = compositionLocalOf { false }

/** Pictures and tests can say a hardware keyboard is attached (true) or not (false); null follows the device. */
val LocalForceKeyboardAttached = staticCompositionLocalOf<Boolean?> { null }

/** True while a hardware keyboard is attached (the Settings shortcut list shows then). */
@Composable
fun keyboardAttached(): Boolean {
    LocalForceKeyboardAttached.current?.let { return it }
    val c = LocalConfiguration.current
    return c.keyboard == Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
}

/** Touch is what drives the screen: no mouse and no keys in use. */
@Composable
fun touchMode(): Boolean = !LocalMouse.current && !keyboardMode()

/** What a control's content needs to colour itself. */
class Look(val focused: Boolean, val pressed: Boolean) {
    /** the text colour on this control */
    fun text(normal: Color = Cinema.Text): Color = if (focused) Cinema.FocusText else normal

    /** second-line colour on this control */
    fun sub(normal: Color = Cinema.Muted): Color = if (focused) Cinema.FocusSub else normal
}

/**
 * A control: tap, long press, keyboard Enter / OK. [base] is its resting background; it fills
 * white while focused from a keyboard (except [FocusLook.Tile] and [FocusLook.Ring]) and
 * lightens while pressed.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Pressable(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    shape: Shape = RoundedCornerShape(8.dp),
    base: Color = Color.Transparent,
    look: FocusLook = FocusLook.Fill,
    enabled: Boolean = true,
    focusRequester: FocusRequester? = null,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable (Look) -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val focusedRaw by source.collectIsFocusedAsState()
    val pressed by source.collectIsPressedAsState()
    val hovered by source.collectIsHoveredAsState()
    // the keyboard's focus, or the mouse over it: the same highlight, as on the PC
    val focused = (focusedRaw && keyboardMode()) || (hovered && LocalMouse.current)
    val bg = when {
        focused && (look == FocusLook.Fill || look == FocusLook.Cta) -> Cinema.FocusFill
        pressed && look != FocusLook.Tile -> if (base == Color.Transparent) Cinema.Pressed else base.compositeOver(Cinema.Pressed)
        else -> base
    }
    var m = modifier
    if (focused && look == FocusLook.Cta) m = m.ring(Cinema.Coral, 4.dp, 4.dp, 9.dp)
    if (focused && look == FocusLook.Ring) m = m.ring(Cinema.Text, 2.dp, 2.dp, 24.dp)
    if (focusRequester != null) m = m.focusRequester(focusRequester)
    Box(
        m.clip(shape)
            .background(bg, shape)
            .hoverable(source, enabled)
            .combinedClickable(
                interactionSource = source,
                indication = null,
                enabled = enabled,
                onLongClick = onLongClick,
                onClick = onClick,
            ),
        contentAlignment = contentAlignment,
    ) {
        content(Look(focused, pressed))
    }
}

private fun Color.compositeOver(top: Color): Color {
    val a = top.alpha
    return Color(red * (1 - a) + top.red * a, green * (1 - a) + top.green * a, blue * (1 - a) + top.blue * a, alpha)
}

/** A ring drawn [gap] outside the bounds, like CSS `outline` with `outline-offset`. */
fun Modifier.ring(color: Color, width: Dp, gap: Dp, radius: Dp): Modifier = drawWithContent {
    drawContent()
    val w = width.toPx()
    val g = gap.toPx() + w / 2
    drawRoundRect(
        color = color,
        topLeft = Offset(-g, -g),
        size = Size(size.width + 2 * g, size.height + 2 * g),
        cornerRadius = CornerRadius(radius.toPx() + g),
        style = Stroke(w),
    )
}

/**
 * Puts the focus on a control when a screen opens with a keyboard or remote in use, so arrows
 * work at once (touch users never see it). Only when the screen opens: a key pressed later (the
 * switch from touch to keyboard) must not take the focus away from a field the user tapped.
 */
@Composable
fun FocusFirst(requester: FocusRequester, key: Any? = Unit) {
    val kb = keyboardMode()
    LaunchedEffect(key) {
        if (kb) runCatching { requester.requestFocus() }
    }
}
