package app.iptviewer.state

import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.setValue
import app.iptviewer.core.Page

/**
 * A long list that crosses from the brain in pages (the whole list, no cap): the screen asks
 * for more as the user nears the end of what is loaded.
 */
class Paged<T>(private val pageSize: Int = 120, private val load: suspend (from: Int, count: Int) -> Page<T>) {
    val items = mutableStateListOf<T>()

    /** the whole list's length, -1 until the first page arrives */
    var total by mutableIntStateOf(-1)
        private set

    private var loading = false
    private var generation = 0

    val complete: Boolean get() = total >= 0 && items.size >= total

    /** Starts over (new filters, new category); loads the first page. */
    suspend fun reset() {
        generation++
        items.clear()
        total = -1
        loading = false
        more()
    }

    /** Loads what is loaded again, in one go: the items stay on the screen until the new ones are in. */
    suspend fun refresh() {
        if (total < 0) return reset()
        val mine = ++generation
        loading = true
        val page = runCatching { load(0, maxOf(items.size, pageSize)) }.getOrNull()
        if (mine != generation) return
        loading = false
        if (page == null) return
        Snapshot.withMutableSnapshot {
            items.clear()
            items.addAll(page.items)
            total = page.total
        }
    }

    /** Loads the next page, unless one is loading or the list is complete. */
    suspend fun more() {
        if (loading || complete) return
        loading = true
        val mine = generation
        val page = runCatching { load(items.size, pageSize) }.getOrNull()
        if (mine != generation) return
        loading = false
        if (page == null) {
            if (total < 0) total = items.size
            return
        }
        items.addAll(page.items)
        total = page.total
    }

    /** Called with the last index shown: loads more when it is near the end. */
    suspend fun near(lastShown: Int) {
        if (lastShown >= items.size - pageSize / 3) more()
    }
}
