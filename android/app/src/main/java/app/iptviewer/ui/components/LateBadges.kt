// IMDb ratings that arrive while the app is open: tiles already drawn, and lists read before, get
// their badge in place. No list is read again, so nothing moves.
package app.iptviewer.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import app.iptviewer.AppState
import app.iptviewer.core.Id

val LocalBadges = staticCompositionLocalOf<AppState?> { null }

/** The badge of a tile (rating, votes): its own, else one that arrived since its list was read. */
@Composable
fun badgeOf(id: Id, imdb: String, votes: String): Pair<String, String> {
    val app = LocalBadges.current
    if (imdb.isNotEmpty() || app == null || app.badges == 0) return imdb to votes
    val late by produceState("" to "", id, app.badges) {
        value = runCatching { app.brain.badges(listOf(id)).first() }.getOrNull()?.let { it[0] to it[1] } ?: ("" to "")
    }
    return late
}
