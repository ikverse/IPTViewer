// The refresh button's state, as on the PC (pc/crates/ui controller.rs) and Samsung
// (samsung/ui/app.ts refreshState): its arrows turn while a background refresh runs, then a tick
// (done) or a warning sign (failed) shows for 3 seconds before it rests again.
package app.iptviewer.services

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

enum class RefreshState { IDLE, BUSY, OK, FAILED }

/** "Catalogue updated": the toast after a refresh the user asked for. */
const val MSG_REFRESHED = "Catalogue updated"

class RefreshButton(private val scope: () -> CoroutineScope, private val restMs: Long = 3_000) {
    private val flow = MutableStateFlow(RefreshState.IDLE)
    val state: StateFlow<RefreshState> = flow
    private var rest: Job? = null

    /** Every state it was put in, in order (the tests read it; a few dozen at most). */
    val seen: MutableList<RefreshState> = java.util.Collections.synchronizedList(ArrayList())

    private fun set(s: RefreshState) {
        flow.value = s
        if (seen.size < 64) seen += s
    }

    val busy: Boolean get() = flow.value == RefreshState.BUSY

    /** A background refresh began: the arrows turn. */
    @Synchronized
    fun started() {
        rest?.cancel()
        set(RefreshState.BUSY)
    }

    /** It ended: a tick or a warning sign, for a moment. */
    @Synchronized
    fun ended(ok: Boolean) {
        rest?.cancel()
        set(if (ok) RefreshState.OK else RefreshState.FAILED)
        rest = scope().launch {
            delay(restMs)
            synchronized(this@RefreshButton) { if (!busy) set(RefreshState.IDLE) }
        }
    }

    /** It was dropped (another provider opened, signed out, the account ended): the arrows rest. */
    @Synchronized
    fun dropped() {
        if (busy) set(RefreshState.IDLE)
    }

    /** Pictures only: show a state without the timer. */
    fun show(s: RefreshState) {
        rest?.cancel()
        set(s)
    }
}
