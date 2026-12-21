// Auto update (not in the mockup, 2026-12-21): with a newer version downloaded, Home shows a
// small button under the banner, as the PC shows one above it. Install hands it to Android.
package app.iptviewer.screens

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.services.updateState
import app.iptviewer.ui.Ic
import app.iptviewer.ui.components.Cta

@Composable
fun UpdateNotice(app: AppState, side: Dp) {
    val u = app.updater ?: return
    val ready = updateState(u).ready ?: return
    Row(Modifier.fillMaxWidth().padding(start = side, end = side, top = 16.dp)) {
        Cta("Update $ready ready · Install", { u.press(app::showToast) }, ic = Ic.Refresh)
    }
}
