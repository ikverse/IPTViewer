// The qualities of every movie and series ("4K · FHD"), for the search results' right end, as
// the PC shows them (controller.rs: m.t.get("Quality")). A title carries no qualities of its
// own, so they are read once per catalogue from the Quality filter: each value's titles.
package app.iptviewer.state

import app.iptviewer.core.Brain
import app.iptviewer.core.Facets
import app.iptviewer.core.Id
import app.iptviewer.core.Lists

object Qualities {
    /** Title id to its qualities, best first, joined with " · ". */
    suspend fun index(brain: Brain): Map<Id, String> {
        val out = HashMap<Id, MutableList<String>>()
        for (list in listOf(Lists.MOVIES, Lists.SERIES)) {
            // the core's order: best first, Other last
            for (v in brain.filterValues(list, Facets.QUALITY, emptyMap())) {
                if (v.count <= 0) continue
                val page = brain.titles(list, mapOf(Facets.QUALITY to v.value), 0, v.count)
                for (t in page.items) out.getOrPut(t.id) { mutableListOf() } += v.label
            }
        }
        return out.mapValues { it.value.joinToString(" · ") }
    }
}
