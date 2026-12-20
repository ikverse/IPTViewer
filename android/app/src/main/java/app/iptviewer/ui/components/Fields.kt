// The Sign in form's fields and the search box.
package app.iptviewer.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.unit.sp
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.Fonts
import app.iptviewer.ui.Ic
import app.iptviewer.ui.Icon
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W600

/**
 * One field of the Sign in form: its name above, a 56 dp box. [secret]: a password field,
 * hidden unless [shown]; it is typed only by the user and never filled in by the app.
 */
@Composable
fun Field(
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    secret: Boolean = false,
    shown: Boolean = false,
    keyboard: KeyboardType = KeyboardType.Text,
    last: Boolean = false,
    onDone: () -> Unit = {},
    focusRequester: FocusRequester? = null,
) {
    val src = remember { MutableInteractionSource() }
    val focused by src.collectIsFocusedAsState()
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        T(label, Type.Meta.copy(color = Cinema.Muted, fontWeight = W600), maxLines = 1)
        var m = Modifier.fillMaxWidth().height(56.dp)
        if (focusRequester != null) m = m.focusRequester(focusRequester)
        PasteArea(value, onValueChange) {
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            modifier = m,
            singleLine = true,
            interactionSource = src,
            textStyle = Type.Body.copy(fontSize = Type.Row.fontSize, textDirection = TextDirection.Content, fontFamily = Fonts.of(value)),
            cursorBrush = SolidColor(Cinema.Coral),
            visualTransformation = if (secret && !shown) PasswordVisualTransformation() else VisualTransformation.None,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None,
                autoCorrectEnabled = false,
                keyboardType = if (secret) (if (shown) KeyboardType.Text else KeyboardType.Password) else keyboard,
                imeAction = if (last) ImeAction.Done else ImeAction.Next,
            ),
            keyboardActions = KeyboardActions(onDone = { onDone() }),
            decorationBox = { inner ->
                Box(
                    Modifier.fillMaxWidth().height(56.dp).clip(RoundedCornerShape(9.dp)).background(Cinema.Surface)
                        .border(if (focused) 2.dp else 1.5.dp, if (focused) Cinema.Text else Cinema.Track, RoundedCornerShape(9.dp))
                        .padding(horizontal = 18.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    if (value.isEmpty() && placeholder.isNotEmpty()) T(placeholder, Type.Body.copy(fontSize = Type.Row.fontSize, color = Cinema.Dim), maxLines = 1)
                    inner()
                }
            },
        )
        }
    }
}

/**
 * The search box (.qbox): the magnifier, then the field. Arabic typing starts from the right
 * (the field takes the direction of what is typed); the placeholder stays on the left.
 */
@Composable
fun SearchBox(value: String, onValueChange: (String) -> Unit, onSearch: () -> Unit, modifier: Modifier = Modifier, focusRequester: FocusRequester? = null) {
    Row(
        modifier.height(44.dp).clip(RoundedCornerShape(9.dp)).background(Cinema.Surface).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(Ic.Search, Cinema.Dim, 20.dp)
        var m = Modifier.weight(1f)
        if (focusRequester != null) m = m.focusRequester(focusRequester)
        PasteArea(value, onValueChange, m) {
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            textStyle = Type.Body.copy(fontSize = Type.Body.fontSize * 1.07f, fontWeight = W600, textDirection = TextDirection.Content, fontFamily = Fonts.of(value)),
            cursorBrush = SolidColor(Cinema.Coral),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { onSearch() }),
            decorationBox = { inner ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) T("Channels, movies, series", Type.Body.copy(fontSize = Type.Body.fontSize * 1.07f, color = Cinema.Dim), maxLines = 1)
                    inner()
                }
            },
        )
        }
    }
}

/**
 * A right click (mouse) on a field offers Paste, as on the PC: the clipboard's text is added at
 * the end of what is typed. Touch keeps the system's own long-press menu.
 */
@Suppress("DEPRECATION")
@Composable
fun PasteArea(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    var at by remember { mutableStateOf<androidx.compose.ui.unit.IntOffset?>(null) }
    val clip = androidx.compose.ui.platform.LocalClipboardManager.current
    val staged = app.iptviewer.ui.layout.LocalStage.current.zoom != 1f
    Box(
        modifier.pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    val e = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                    if (e.type == androidx.compose.ui.input.pointer.PointerEventType.Press && e.buttons.isSecondaryPressed) {
                        val p = e.changes.first().position
                        at = androidx.compose.ui.unit.IntOffset(p.x.toInt(), p.y.toInt())
                        e.changes.forEach { it.consume() }
                    }
                }
            }
        },
    ) {
        content()
        val o = at
        if (o != null) {
            androidx.compose.ui.window.Popup(offset = o, onDismissRequest = { at = null }) {
                Box(Modifier.clip(RoundedCornerShape(9.dp)).background(Cinema.Surface).border(1.dp, Cinema.Track, RoundedCornerShape(9.dp)).padding(6.dp)) {
                    app.iptviewer.ui.focus.Pressable(
                        onClick = {
                            at = null
                            val t = clip.getText()?.text.orEmpty().replace("\n", " ")
                            if (t.isNotEmpty()) onValueChange(value + t)
                        },
                        modifier = Modifier.height(if (staged) 60.dp else 44.dp),
                        look = app.iptviewer.ui.focus.FocusLook.Fill,
                        contentAlignment = Alignment.CenterStart,
                    ) { look ->
                        T("Paste", Type.BodyStrong.copy(fontSize = if (staged) 24.sp else 15.sp), Modifier.padding(horizontal = 18.dp), color = look.text(), maxLines = 1)
                    }
                }
            }
        }
    }
}
