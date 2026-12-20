package app.iptviewer.state

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.iptviewer.core.Facets
import app.iptviewer.core.FilterInfo
import app.iptviewer.core.Filters

/**
 * The filter row of one list (Live TV, Movies or Series): which values are chosen, and which
 * filter has its second row of values open. Pressing a filter opens its values; pressing the
 * open filter again, choosing a value, or Back closes them (PLAN.md, "Filter row").
 */
class FilterRowState(chosen: Filters = emptyMap()) {
    var chosen: Filters by mutableStateOf(chosen)
        private set

    /** the filter whose values are open, or null */
    var open: String? by mutableStateOf(null)
        private set

    /** true when the values row has just opened from closed (it slides in); false when it switched filters */
    var fresh: Boolean by mutableStateOf(false)
        private set

    fun press(facet: String) {
        if (open == facet) {
            open = null
            fresh = false
        } else {
            fresh = open == null
            open = facet
        }
    }

    /** A value of the open filter; null is All. Closes the values row. */
    fun choose(facet: String, value: String?) {
        chosen = if (value == null) chosen - facet else chosen + (facet to value)
        open = null
        fresh = false
    }

    fun clear() {
        chosen = emptyMap()
        open = null
        fresh = false
    }

    /** Back: closes the open values row. True when there was one to close. */
    fun close(): Boolean {
        if (open == null) return false
        open = null
        fresh = false
        return true
    }

    /** Filters the brain no longer offers (another category, another catalogue) are dropped. */
    fun keepOnly(offered: Collection<String>) {
        val kept = chosen.filterKeys { it in offered }
        if (kept != chosen) chosen = kept
        if (open != null && open !in offered) open = null
    }

    companion object {
        /** What a filter's tab says: "Language", or "Language: Arabic" once a value is chosen. */
        fun label(info: FilterInfo): String = if (info.value == null) info.facet else "${info.facet}: ${info.shown}"

        /** What a value tab says. */
        fun valueLabel(value: String, label: String): String = if (value == Facets.OTHER) "Other" else label
    }
}
