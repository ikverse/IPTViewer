// The player's words and small sums, as the PC has them (pc/crates/ui/src/controller.rs):
// pure functions, so they can be tested without a player.
package app.iptviewer.playback

import app.iptviewer.core.Brain
import app.iptviewer.core.ChannelRow
import app.iptviewer.core.Id
import kotlin.math.abs
import kotlin.math.floor

object PlayerWords {
    /** The live top line: "7 · Nile Sports · FHD", always with the channel's own category. */
    fun liveKicker(num: Int, shelf: String?, version: String?): String =
        listOfNotNull(num.toString(), shelf?.takeIf { it.isNotEmpty() }, version?.takeIf { it.isNotEmpty() }).joinToString(" · ")

    /** An episode's title in the player: "Episode 3", as on the PC. */
    fun episodeTitle(ep: Int) = "Episode $ep"

    /** After a 10-second skip with the controls hidden: "+10s · 12:34" or "−10s · 12:24". */
    fun seekToast(delta: Double, pos: Double): String =
        "${if (delta >= 0) "+" else "−"}${abs(delta).toInt()}s · ${clock(pos)}"

    /** A jump with 0 to 9 with the controls hidden: "30% · 12:34". */
    fun jumpToast(tenths: Int, pos: Double) = "${tenths * 10}% · ${clock(pos)}"

    /** Changing channel with the controls hidden: "7 · Nile Sports". */
    fun zapToast(c: ChannelRow) = "${c.num} · ${c.name}"

    /** The channel [step] away from [current] in [all] (every channel, in number order), round the ends. */
    fun zapTo(all: List<Id>, current: Id, step: Int): Id? {
        if (all.isEmpty()) return null
        val i = all.indexOf(current).coerceAtLeast(0)
        return all[((i + step) % all.size + all.size) % all.size]
    }

    /** The time bar: where [x] falls along [width], 0 to 1. */
    fun fraction(x: Float, width: Float): Float = if (width <= 0f) 0f else (x / width).coerceIn(0f, 1f)

    /** The time at [fraction] of [len] seconds, whole seconds (the bubble over the bar). */
    fun secondsAt(fraction: Float, len: Double): Double = if (len <= 0) 0.0 else floor(fraction.coerceIn(0f, 1f) * len)
}

/** A channel's own category (the PC's "st.cat"): the first category other than All and Favourites that has it. */
suspend fun Brain.shelfOf(id: Id): String? {
    for (c in runCatching { liveCategories(emptyMap()) }.getOrDefault(emptyList())) {
        if (c.name == "All" || c.name == "Favourites" || c.count <= 0) continue
        val page = runCatching { channels(c.name, emptyMap(), 0, c.count) }.getOrNull() ?: continue
        if (page.items.any { it.id == id }) return c.name
    }
    return null
}
