// What opens over a screen: the bottom sheet (a side panel on a wide window), the toast, the
// No internet bar, a question with two answers, and the profile menu. All drawn inside the
// screen's own tree (no separate windows), so they turn and fold with it.
package app.iptviewer.ui.components

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.focus.FocusFirst
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable

/** Swallows taps so they do not reach what is behind. */
@Composable
private fun Modifier.blockTaps(onTap: () -> Unit = {}): Modifier {
    val src = remember { MutableInteractionSource() }
    return this.clickable(interactionSource = src, indication = null, onClick = onTap)
}

/**
 * The sheet (.sheet): from the bottom on a narrow window, at most 72% of the height; on a wide
 * window a panel at the end edge, as the big screen's side panels. The scrim closes it.
 */
@Composable
fun Sheet(
    onDismiss: () -> Unit,
    wide: Boolean,
    modifier: Modifier = Modifier,
    panelWidth: Dp = 400.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    Box(modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().background(Cinema.Scrim).blockTaps(onDismiss))
        if (wide) {
            Column(
                Modifier.align(Alignment.CenterEnd).width(panelWidth).fillMaxHeight().background(Cinema.Surface)
                    .blockTaps().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 24.dp),
                content = content,
            )
        } else {
            Column(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().fractionMaxHeight(0.72f)
                    .clip(RoundedCornerShape(topStart = 14.dp, topEnd = 14.dp)).background(Cinema.Surface)
                    .blockTaps().verticalScroll(rememberScrollState()).padding(start = 8.dp, end = 8.dp, top = 6.dp, bottom = 20.dp),
                content = content,
            )
        }
    }
}

/** At most [f] of the space it is given. */
fun Modifier.fractionMaxHeight(f: Float): Modifier = layout { m, c ->
    val max = (c.maxHeight * f).toInt()
    val p = m.measure(c.copy(maxHeight = max.coerceAtLeast(c.minHeight)))
    layout(p.width, p.height) { p.place(0, 0) }
}

/** A heading in a sheet (.sheet h2): 13 dp, 600, dim. */
@Composable
fun SheetHead(text: String) {
    T(text, Type.SheetHead, Modifier.padding(start = 8.dp, end = 8.dp, top = 16.dp, bottom = 6.dp), maxLines = 1)
}

/**
 * The player's panels' top: Back alone on the top row, the title on its own line under it
 * (PC app, "Player side panels").
 */
@Composable
fun PanelTop(title: String, onBack: () -> Unit, focus: FocusRequester? = null) {
    Column(Modifier.fillMaxWidth().padding(start = 4.dp, top = 8.dp)) {
        SlimButton("Back", Ic.Back, onBack, focusRequester = focus)
        T(title, Type.Meta.copy(color = Cinema.Muted), Modifier.padding(start = 4.dp, top = 14.dp, bottom = 8.dp), maxLines = 1)
    }
    if (focus != null) FocusFirst(focus)
}

/** The player's slim glass button with an icon (Back). */
@Composable
fun SlimButton(text: String, ic: Ic?, onClick: () -> Unit, modifier: Modifier = Modifier, focusRequester: FocusRequester? = null) {
    Pressable(
        onClick = onClick,
        modifier = modifier.height(44.dp),
        shape = RoundedCornerShape(9.dp),
        base = Cinema.Glass,
        look = FocusLook.Fill,
        focusRequester = focusRequester,
    ) { look ->
        Row(Modifier.fillMaxHeight().padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (ic != null) Icon(ic, look.text(), 16.dp)
            T(text, Type.Button, color = look.text(), maxLines = 1)
        }
    }
}

/** The toast (#psnack): light, above the bottom bar, for about 1.8 s. */
@Composable
fun BoxScope.ToastView(text: String?, bottom: Dp, top: Dp? = null) {
    // [top]: under the top of the window instead (the player, whose buttons fill the bottom)
    val place = if (top != null) {
        Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)).padding(start = 16.dp, end = 16.dp, top = top)
    } else {
        Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = bottom)
    }
    AnimatedVisibility(
        visible = text != null,
        enter = fadeIn(),
        exit = fadeOut(),
        modifier = place,
    ) {
        Box(Modifier.widthIn(max = 560.dp).fillMaxWidth().clip(RoundedCornerShape(9.dp)).background(Cinema.Text).padding(horizontal = 16.dp, vertical = 12.dp)) {
            T(text ?: "", Type.BodyStrong.copy(color = Cinema.Ground), maxLines = 3)
        }
    }
}

/** The No internet bar, across the top of the screen. */
@Composable
fun OfflineBar(text: String, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().background(Cinema.On).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(Ic.Warn, Cinema.CoralText, 18.dp)
        T(text, Type.Sub.copy(color = Cinema.Soft), Modifier.weight(1f), maxLines = 3)
    }
}

/** A question with a yes and a no: "Remove from Continue watching?", "Remove this provider?". */
@Composable
fun ConfirmBox(title: String, text: String, yes: String, onYes: () -> Unit, onNo: () -> Unit) {
    val first = remember { FocusRequester() }
    Box(Modifier.fillMaxSize().background(Cinema.Scrim).blockTaps(onNo), contentAlignment = Alignment.Center) {
        Column(
            Modifier.padding(24.dp).widthIn(max = 420.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Cinema.Surface).blockTaps().padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            T(title, Type.Row.copy(fontSize = Type.Title.fontSize * 0.83f))
            if (text.isNotEmpty()) T(text, Type.Paragraph, maxLines = 3)
            Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Cta(yes, onYes, primary = true, focusRequester = first)
                Cta("Cancel", onNo)
            }
        }
    }
    FocusFirst(first)
}

/** The profile menu: under the profile circle, at the top end of the screen. */
@Composable
fun ProfileMenu(items: List<Pair<String, () -> Unit>>, onDismiss: () -> Unit, top: Dp = 56.dp) {
    val first = remember { FocusRequester() }
    Box(Modifier.fillMaxSize().blockTaps(onDismiss)) {
        Column(
            Modifier.align(Alignment.TopEnd).padding(top = top, end = 8.dp).width(260.dp).clip(RoundedCornerShape(12.dp))
                .background(Cinema.Surface).blockTaps().padding(8.dp),
        ) {
            items.forEachIndexed { i, (label, act) ->
                Pressable(onClick = act, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp), look = FocusLook.Fill, focusRequester = if (i == 0) first else null) { look ->
                    T(label, Type.Body.copy(fontSize = Type.Row.fontSize), Modifier.padding(horizontal = 16.dp, vertical = 14.dp), color = look.text(), maxLines = 1)
                }
            }
        }
    }
    FocusFirst(first)
}

/** A thin rule. */
@Composable
fun Rule(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(1.dp).background(Cinema.Line))
}
