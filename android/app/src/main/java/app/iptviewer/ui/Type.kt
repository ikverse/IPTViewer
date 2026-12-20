package app.iptviewer.ui

import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import app.iptviewer.R

/** Manrope for everything; Noto Sans Arabic for Arabic titles, at the asked weight (both variable fonts). */
@OptIn(ExperimentalTextApi::class)
object Fonts {
    private fun manrope(w: Int) = Font(R.font.manrope, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w)))
    private fun arabic(w: Int) = Font(R.font.noto_sans_arabic, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w)))

    val Manrope = FontFamily(manrope(400), manrope(500), manrope(600), manrope(700), manrope(800))
    val Arabic = FontFamily(arabic(400), arabic(500), arabic(600), arabic(700), arabic(800))

    private val arabicRange = '\u0600'..'\u06FF'
    private val arabicExtra = '\u0750'..'\u077F'
    private val arabicForms = '\uFB50'..'\uFEFF'

    fun hasArabic(text: String): Boolean = text.any { it in arabicRange || it in arabicExtra || it in arabicForms }

    /** Arabic text in Noto Sans Arabic, anything else in Manrope. */
    fun of(text: String): FontFamily = if (hasArabic(text)) Arabic else Manrope
}

val W400 = FontWeight(400)
val W500 = FontWeight(500)
val W600 = FontWeight(600)
val W700 = FontWeight(700)
val W800 = FontWeight(800)

/**
 * Every line exactly its line height, whatever the script: Noto Sans Arabic's taller ascent and
 * descent would otherwise make an Arabic line taller than a Latin one beside it (an Arabic title
 * pushed the line under it lower than its neighbours'). The glyphs sit centred in the line.
 */
val SameLineHeight = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None, LineHeightStyle.Mode.Fixed)
private val NoFontPadding = PlatformTextStyle(includeFontPadding = false)

/** The type scale from mockup/phone.css (px there are dp/sp here). */
object Type {
    private fun s(size: Int, line: Int, weight: FontWeight = W400, color: Color = Cinema.Text) =
        TextStyle(
            fontFamily = Fonts.Manrope, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, color = color,
            lineHeightStyle = SameLineHeight, platformStyle = NoFontPadding,
        )

    /** body: 15px / 1.4 */
    val Body = s(15, 21)
    val BodyStrong = s(15, 21, W600)
    val Header = s(24, 32, W800)
    val Logo = s(22, 28, W800)
    val Hero = s(36, 42, W800)
    val Title = s(24, 30, W800)
    val Kicker = s(13, 18, W600, Cinema.CoralText)
    val Meta = s(14, 20, color = Cinema.Soft)
    val MetaDim = s(14, 20, color = Cinema.Muted)
    val Num = s(13, 18, color = Cinema.Dim)
    val Row = s(17, 22, W800)
    val CapName = s(13, 17, W600)
    val Cap = s(12, 16, color = Cinema.Muted)
    val Small = s(12, 16, color = Cinema.Muted)
    val SmallDim = s(12, 16, color = Cinema.Dim)
    val Sub = s(13, 18, color = Cinema.Muted)
    val From = s(12, 16, color = Cinema.Dim)
    val Tab = s(15, 21, W600, Cinema.Muted)
    val Nav = s(12, 16, W600, Cinema.Dim)
    val Button = s(15, 21, W600)
    val ButtonStrong = s(15, 21, W800, Cinema.OnCoral)
    val SheetHead = s(13, 18, W600, Cinema.Dim)
    val ArtTitle = s(15, 18, W800)
    val Paragraph = s(15, 22, color = Cinema.Muted)
    val AuthTitle = s(28, 34, W800)
}

/**
 * Text in the app's style. Titles that may be Arabic go through here: Arabic is read right to
 * left in Noto Sans Arabic but keeps the same left edge as everything else, as in the mockup
 * (`[dir="auto"] { text-align: left }`).
 */
@Composable
fun T(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    maxLines: Int = Int.MAX_VALUE,
    align: TextAlign = TextAlign.Left,
    size: TextUnit = TextUnit.Unspecified,
) {
    val arabic = Fonts.hasArabic(text)
    var st = style.copy(textAlign = align, textDirection = TextDirection.Content, lineHeightStyle = SameLineHeight, platformStyle = NoFontPadding)
    if (arabic) st = st.copy(fontFamily = Fonts.Arabic)
    if (color != Color.Unspecified) st = st.copy(color = color)
    if (size != TextUnit.Unspecified) st = st.copy(fontSize = size)
    BasicText(text, modifier.oneLine(st, maxLines), st, maxLines = maxLines, overflow = if (maxLines == Int.MAX_VALUE) TextOverflow.Clip else TextOverflow.Ellipsis)
}

/**
 * A one-line text takes exactly its line height, so a row of texts lines up whatever their
 * script: Noto Sans Arabic's glyphs are taller than Manrope's, and a line of Arabic would
 * otherwise push the line under it down. The glyphs stay centred and are drawn in full.
 */
@Composable
private fun Modifier.oneLine(style: TextStyle, maxLines: Int): Modifier {
    if (maxLines != 1 || !style.lineHeight.isSp) return this
    val h = with(LocalDensity.current) { style.lineHeight.toDp() }
    return this.height(h).wrapContentHeight(Alignment.CenterVertically, unbounded = true)
}

@Composable
fun T(text: AnnotatedString, style: TextStyle, modifier: Modifier = Modifier, maxLines: Int = Int.MAX_VALUE) {
    BasicText(text, modifier.oneLine(style, maxLines), style.copy(textAlign = TextAlign.Left, textDirection = TextDirection.Content, lineHeightStyle = SameLineHeight, platformStyle = NoFontPadding), maxLines = maxLines, overflow = TextOverflow.Ellipsis)
}
