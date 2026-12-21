// Settings, as on the Samsung app (samsung/ui/screens/settings.ts): Provider, Playback,
// Display (Text size), Library (the two Clear actions ask for a second press; Export / Import
// settings through the system's file picker), About with the TVmaze credit. No Diagnostics.
package app.iptviewer.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.iptviewer.AppState
import app.iptviewer.ui.focus.keyboardAttached
import app.iptviewer.ui.layout.LocalWindow
import app.iptviewer.wide.SHORTCUTS
import app.iptviewer.wide.SRow
import app.iptviewer.wide.WideSettings
import app.iptviewer.core.Setting
import app.iptviewer.core.SettingKeys
import app.iptviewer.nav.Route
import app.iptviewer.readable
import app.iptviewer.services.SettingsInfo
import app.iptviewer.services.updateState
import app.iptviewer.ui.components.Header
import app.iptviewer.ui.components.SettingHead
import app.iptviewer.ui.components.SettingItem
import kotlinx.coroutines.launch

@Composable
fun SettingsScreen(app: AppState) {
    var version by remember { mutableIntStateOf(0) }
    // a sync started or ended, or the account changed: the rows follow
    val accountVersion by app.services.accountVersion.collectAsState()
    val info by produceState<SettingsInfo?>(null, version, app.changes, accountVersion) { value = runCatching { app.services.settingsInfo() }.getOrNull() }
    val settings by produceState(emptyList<Setting>(), version, app.changes) { value = runCatching { app.brain.settings() }.getOrDefault(emptyList()) }
    var confirm by remember { mutableStateOf("") }
    var importLines by remember { mutableStateOf<List<String>?>(null) }
    val update = updateState(app.updater)
    val scope = rememberCoroutineScope()
    fun value(k: String) = settings.firstOrNull { it.key == k }?.value ?: ""
    fun title(k: String, fallback: String) = settings.firstOrNull { it.key == k }?.title ?: fallback

    fun cycle(k: String) {
        confirm = ""
        importLines = null
        scope.launch {
            runCatching { app.brain.cycleSetting(k) }
            if (k == SettingKeys.TEXT_SIZE) app.loadTextSize()
            // Matches turned on: the schedule now; on or off, Live TV loads again
            if (k == SettingKeys.MATCHES) {
                if (value(k) == "Off") app.services.matchesNow()
                app.changed()
            }
            version++
        }
    }

    fun clear(what: String) {
        importLines = null
        if (confirm != what) {
            confirm = what
            return
        }
        confirm = ""
        scope.launch {
            if (what == "history") app.brain.clearHistory() else app.brain.clearAllMarks()
            app.showToast(if (what == "history") "Watch history cleared" else "Skip marks cleared")
            app.changed()
        }
    }

    val rows = buildList {
        fun head(t: String) = add(SRow.Head(t))
        fun item(t: String, v: String, onClick: (() -> Unit)?, strong: Boolean = false, sub: String = "") = add(SRow.Item(t, v, onClick, strong, sub))

        // the IPTViewer account (not in the mockup, 2026-12-19), first as on the PC
        head("Account")
        val syncEmail = info?.syncEmail
        if (syncEmail != null) {
            item("Signed in as", syncEmail, null)
            item(info?.syncLine ?: "", "", null)
            item("Sync now", "", { confirm = ""; app.services.syncNow() })
            item("Sign out of sync", if (confirm == "account") "Press again to sign out" else "", {
                importLines = null
                if (confirm != "account") {
                    confirm = "account"
                } else {
                    confirm = ""
                    scope.launch {
                        app.services.accountSignOut()
                        app.showToast("Signed out of sync")
                    }
                }
            }, strong = confirm == "account")
        } else {
            item("Sync across devices", "Off", { confirm = ""; app.nav.go(Route.Account) })
        }

        head("Provider")
        item("Account", info?.account ?: "", null)
        item("Last synced", info?.synced ?: "", null)
        item("Refresh catalogue now", "", { app.services.refresh() })
        item("Switch provider", "", { app.nav.reset(Route.Providers) })
        item("Sign out", "", {
            scope.launch {
                app.services.signOut()
                app.showToast("Signed out")
                app.nav.reset(Route.Providers)
            }
        })

        // the PC's order: Provider, Display, Playback, Library, About
        head("Display")
        item(title(SettingKeys.TEXT_SIZE, "Text size"), value(SettingKeys.TEXT_SIZE).ifEmpty { "Medium" }, { cycle(SettingKeys.TEXT_SIZE) })

        // Live TV › Matches on or off (as the PC has it, 2026-12-18)
        head("Live TV")
        item(title(SettingKeys.MATCHES, "Matches"), value(SettingKeys.MATCHES).ifEmpty { "On" }, { cycle(SettingKeys.MATCHES) }, sub = "Football matches on beIN, in Live TV")

        head("Playback")
        for (k in listOf(SettingKeys.AUTOSKIP, SettingKeys.AUDIO, SettingKeys.SUBS)) {
            val fallback = when (k) { SettingKeys.AUTOSKIP -> "Skip intro automatically"; SettingKeys.AUDIO -> "Preferred audio"; else -> "Subtitles by default" }
            item(title(k, fallback), value(k), { cycle(k) })
        }

        head("Library")
        item("Clear watch history", if (confirm == "history") "Press again to clear" else "", { clear("history") }, strong = true)
        item("Clear skip marks", if (confirm == "marks") "Press again to clear" else "", { clear("marks") }, strong = true)
        item("Export settings", "To a file", {
            confirm = ""
            importLines = null
            scope.launch { app.showToast(app.services.exportSettings()) }
        })
        val lines = importLines
        if (lines == null) {
            item("Import settings", "From a file", {
                confirm = ""
                scope.launch {
                    val offer = app.services.previewImport()
                    if (offer.message != null) app.showToast(offer.message) else importLines = offer.lines
                }
            })
        } else {
            item("Import settings", "Press again to import", {
                importLines = null
                scope.launch {
                    app.showToast(app.services.importSettings())
                    app.loadTextSize()
                    app.changed()
                    version++
                }
            }, strong = true)
            for (l in lines) item(l, "", null)
        }

        head("About")
        item("Version", info?.version ?: "", null)
        // auto update (not in the mockup, 2026-12-21), as on the PC
        app.updater?.let { u ->
            val ready = update.ready
            if (ready != null) item("Install update", "Version $ready is ready", { u.press(app::showToast) }, strong = true)
            else item("Check for updates", update.line, { u.press(app::showToast) })
        }
        item("Series posters from TVmaze.com (CC BY-SA)", "", null)
    }

    if (LocalWindow.current.wide) {
        WideSettings(rows, keyboardAttached())
        return
    }
    LazyColumn(Modifier.fillMaxSize(), state = rememberLazyListState(), contentPadding = PaddingValues(bottom = 32.dp)) {
        item("head") { Header("Settings", onBack = { app.back() }) }
        item("body") {
            Column(Modifier.readable().fillMaxWidth().padding(horizontal = 16.dp)) {
                for (r in rows) when (r) {
                    is SRow.Head -> SettingHead(r.text)
                    is SRow.Item -> SettingItem(r.title, r.value, r.onClick, valueStrong = r.strong, sub = r.sub)
                }
                // a keyboard attached: the player's keys, as the PC lists them
                if (keyboardAttached()) {
                    SettingHead("Keyboard shortcuts")
                    for ((k, w) in SHORTCUTS) SettingItem(k, w, null)
                }
            }
        }
    }
}
