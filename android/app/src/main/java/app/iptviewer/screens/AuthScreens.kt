// The screens without the bar: Choose a provider, Sign in and Edit provider (the same form; on
// Edit an empty password keeps the saved one), the first sync with its counts and bars, and
// Account expired. The password is typed by the user only; the screen hands it to Services
// and forgets it.
package app.iptviewer.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.iptviewer.AppState
import app.iptviewer.state.RemoveRule
import app.iptviewer.state.SignInCheck
import app.iptviewer.state.SignInField
import app.iptviewer.state.SyncFailure
import app.iptviewer.Confirm
import app.iptviewer.nav.Route
import app.iptviewer.services.ProviderForm
import app.iptviewer.services.ProviderInfo
import app.iptviewer.services.SyncState
import app.iptviewer.services.SyncStep
import app.iptviewer.ui.Cinema
import app.iptviewer.ui.T
import app.iptviewer.ui.Type
import app.iptviewer.ui.W800
import app.iptviewer.ui.components.Cta
import app.iptviewer.ui.components.Field
import app.iptviewer.ui.components.Logo
import app.iptviewer.ui.components.ProgressBar
import app.iptviewer.ui.focus.FocusFirst
import app.iptviewer.ui.focus.FocusLook
import app.iptviewer.ui.focus.Pressable
import app.iptviewer.ui.layout.LocalWindow
import kotlinx.coroutines.launch

const val STORE_NOTE = "Logins stay on this device, in Android’s own keystore."

/** The centred column of these screens: 560 dp at most, the logo on top. */
@Composable
private fun AuthBox(centre: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val wide = LocalWindow.current.wide
    Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = if (centre || wide) Alignment.Center else Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = 600.dp).fillMaxWidth().padding(horizontal = 24.dp, vertical = if (wide) 40.dp else 28.dp),
            verticalArrangement = Arrangement.spacedBy(0.dp),
        ) {
            Logo(if (wide) 40.sp else 32.sp)
            Box(Modifier.padding(top = if (wide) 36.dp else 28.dp))
            content()
        }
    }
}

@Composable
private fun AuthTitle(text: String) {
    T(text, Type.AuthTitle)
}

@Composable
private fun AuthMeta(text: String) {
    T(text, Type.Paragraph.copy(color = Cinema.Muted), Modifier.padding(top = 8.dp))
}

@Composable
private fun Note(text: String) {
    T(text, Type.From.copy(fontSize = 13.sp, lineHeight = 18.sp), Modifier.padding(top = 24.dp))
}

// ------------------------------------------------------------------ Choose a provider

@Composable
fun ProvidersScreen(app: AppState) {
    val providers by app.services.providers.collectAsState()
    val scope = rememberCoroutineScope()
    val wide = LocalWindow.current.wide
    val first = remember { FocusRequester() }
    // Remove's first press: "Press again to remove" (the PC's way); the second removes
    var armed by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(providers.isEmpty()) {
        if (providers.isEmpty()) app.nav.reset(Route.SignIn())
    }
    AuthBox {
        AuthTitle("Choose a provider")
        AuthMeta("Each provider keeps its own lists, history, My list and favourites.")
        Box(Modifier.padding(top = 20.dp))
        providers.forEachIndexed { i, p ->
            ProviderCard(
                p, wide,
                onOpen = {
                    scope.launch {
                        val to = app.services.chooseProvider(p.id)
                        app.changed()
                        app.loadTextSize()
                        app.nav.reset(to)
                    }
                },
                onEdit = { armed = null; app.nav.go(Route.SignIn(editId = p.id, canGoBack = true)) },
                onRemove = {
                    val (now, remove) = RemoveRule.press(armed, p.id)
                    armed = now
                    if (remove) scope.launch { app.services.removeProvider(p.id) }
                },
                removeLabel = if (armed == p.id) RemoveRule.ARMED else "Remove",
                focus = if (i == 0) first else null,
            )
        }
        Box(Modifier.padding(top = 18.dp)) { Cta("Add provider", { app.nav.go(Route.SignIn(canGoBack = true)) }) }
        Note(STORE_NOTE)
    }
    FocusFirst(first)
}

@Composable
private fun ProviderCard(p: ProviderInfo, wide: Boolean, onOpen: () -> Unit, onEdit: () -> Unit, onRemove: () -> Unit, focus: FocusRequester?, removeLabel: String = "Remove") {
    val card: @Composable (Modifier) -> Unit = { m ->
        Pressable(onClick = onOpen, modifier = m, shape = RoundedCornerShape(12.dp), base = Cinema.Surface, look = FocusLook.Fill, focusRequester = focus) { look ->
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 18.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                T(p.name, Type.Row.copy(fontSize = 20.sp, lineHeight = 26.sp), color = look.text(), maxLines = 1)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.padding(end = 10.dp).size(10.dp).clip(CircleShape).background(when (p.tone) { 1 -> Cinema.Good; 2 -> Cinema.Coral; else -> Cinema.Waiting }))
                    T(p.status, Type.BodyStrong, color = look.text(), maxLines = 1)
                }
                if (p.synced.isNotEmpty()) T(p.synced, Type.Sub, color = look.sub(), maxLines = 1)
            }
        }
    }
    if (wide) {
        Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            card(Modifier.weight(1f))
            Cta("Edit", onEdit)
            Cta(removeLabel, onRemove)
        }
    } else {
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            card(Modifier.fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Cta("Edit", onEdit)
                Cta(removeLabel, onRemove)
            }
        }
    }
}

// ------------------------------------------------------------------ Sign in / Edit provider

@Composable
fun SignInScreen(app: AppState, route: Route.SignIn) {
    val providers by app.services.providers.collectAsState()
    val editing = route.editId?.let { id -> providers.firstOrNull { it.id == id } }
    val scope = rememberCoroutineScope()
    var name by rememberSaveable { mutableStateOf(editing?.name ?: "") }
    var address by rememberSaveable { mutableStateOf(editing?.address ?: "") }
    var user by rememberSaveable { mutableStateOf(editing?.username ?: "") }
    // the password is never saved with the screen's state, so it is never written anywhere
    var password by remember { mutableStateOf("") }
    var shown by remember { mutableStateOf(false) }
    // a failed first download comes back here with the PC's message under the fields
    var error by remember { mutableStateOf(app.signInError.also { app.signInError = "" }) }
    var busy by remember { mutableStateOf(false) }
    val retry = route.retry && editing != null
    // a provider from the IPTViewer account: only its password is typed here, then it opens
    val again = route.again && editing != null
    val first = remember { FocusRequester() }
    val fields = mapOf(SignInField.NAME to first, SignInField.ADDRESS to remember { FocusRequester() }, SignInField.USERNAME to remember { FocusRequester() }, SignInField.PASSWORD to remember { FocusRequester() })
    val firstStart = route.editId == null && !route.canGoBack
    val accountVersion by app.services.accountVersion.collectAsState()
    val signedIn = remember(accountVersion) { app.services.accountEmail != null }

    // the first sign-in has nowhere to go back to
    BackHandler(enabled = !route.canGoBack) { }

    // the first start: providers from the IPTViewer account arrived, so Sign in gives way to them
    LaunchedEffect(firstStart && providers.isNotEmpty()) {
        if (firstStart && providers.isNotEmpty()) app.nav.reset(Route.Providers)
    }

    fun submit() {
        if (busy) return
        // the PC's checks first: the message, and the cursor in the first field to fix
        SignInCheck.check(name, address, user, password.isEmpty(), editing != null)?.let { bad ->
            error = bad.message
            runCatching { fields.getValue(bad.field).requestFocus() }
            return
        }
        busy = true
        error = ""
        scope.launch {
            val r = app.services.saveProvider(ProviderForm(editing?.id, name, address, user, password))
            busy = false
            if (r != null) {
                error = r
                return@launch
            }
            password = ""
            if (again) {
                val to = app.services.chooseProvider(editing!!.id)
                app.changed()
                app.loadTextSize()
                app.nav.reset(to)
            } else if (retry) {
                app.nav.reset(Route.Sync())
            } else if (editing != null) {
                app.showToast("Provider saved")
                app.nav.back()
            } else {
                app.nav.reset(Route.Sync())
            }
        }
    }

    AuthBox {
        AuthTitle(if (editing != null && !retry && !again) "Edit provider" else "Sign in to your provider")
        AuthMeta("Use the address, username and password your IPTV provider gave you.")
        Column(Modifier.padding(top = 24.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Field("Name", name, { name = it }, placeholder = "Home", focusRequester = first)
            Field("Provider address", address, { address = it }, placeholder = "http://provider.example:8080", keyboard = KeyboardType.Uri, focusRequester = fields[SignInField.ADDRESS])
            Field("Username", user, { user = it }, focusRequester = fields[SignInField.USERNAME])
            Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Field(
                    "Password", password, { password = it }, Modifier.weight(1f),
                    placeholder = if (editing != null && !again) "Leave empty to keep the saved password" else "",
                    secret = true, shown = shown, last = true, onDone = { submit() }, focusRequester = fields[SignInField.PASSWORD],
                )
                Box(Modifier.padding(bottom = 5.dp)) { Cta(if (shown) "Hide" else "Show", { shown = !shown }) }
            }
        }
        if (error.isNotEmpty()) T(error, Type.BodyStrong.copy(color = Cinema.CoralText), Modifier.padding(top = 16.dp), maxLines = 3)
        Row(Modifier.padding(top = 28.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Cta(if (busy) "Checking…" else if (editing != null && !retry && !again) "Save" else "Sign in", { submit() }, primary = true, padding = 32.dp)
            if (route.canGoBack) Cta("Back", { if (again) app.nav.reset(Route.Providers) else app.nav.back() })
        }
        // the first start: the providers from the IPTViewer account, with only their passwords to type
        if (firstStart && !signedIn) {
            Box(Modifier.padding(top = 14.dp)) { Cta("Sign in to your IPTViewer account", { app.nav.go(Route.Account) }) }
        }
        Note(if (editing != null) STORE_NOTE else "Your login stays on this device, in Android’s own keystore.")
    }
    // filled in from the account: the cursor waits in the password
    FocusFirst(if (again) fields.getValue(SignInField.PASSWORD) else first)
}

// ------------------------------------------------------------------ the IPTViewer account

/** The IPTViewer account (not in the mockup, 2026-12-19): sign in, create one, the reset email, as on the PC. */
@Composable
fun AccountScreen(app: AppState) {
    val scope = rememberCoroutineScope()
    var email by rememberSaveable { mutableStateOf("") }
    // the password is never saved with the screen's state, so it is never written anywhere
    var password by remember { mutableStateOf("") }
    var shown by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }
    var good by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    val first = remember { FocusRequester() }

    fun submit(create: Boolean) {
        if (busy) return
        busy = true
        message = ""
        val typed = password
        password = ""
        scope.launch {
            val r = app.services.accountSignIn(email, typed, create)
            busy = false
            if (r != null) {
                good = false
                message = r.ifEmpty { "That did not work." }
                return@launch
            }
            app.showToast("Signed in. Your lists will sync.")
            app.nav.back()
        }
    }

    fun forgot() {
        if (busy) return
        scope.launch {
            val (ok, text) = app.services.accountForgot(email)
            good = ok
            message = text
        }
    }

    AuthBox {
        AuthTitle("IPTViewer account")
        AuthMeta("Sync My list, watch history, skip marks and settings across your devices.")
        Column(Modifier.padding(top = 24.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Field("Email", email, { email = it }, keyboard = KeyboardType.Email, focusRequester = first)
            Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Field(
                    "Password", password, { password = it }, Modifier.weight(1f),
                    placeholder = "At least 8 characters", secret = true, shown = shown, last = true, onDone = { submit(false) },
                )
                Box(Modifier.padding(bottom = 5.dp)) { Cta(if (shown) "Hide" else "Show", { shown = !shown }) }
            }
        }
        if (message.isNotEmpty()) T(message, Type.BodyStrong.copy(color = if (good) Cinema.Muted else Cinema.CoralText), Modifier.padding(top = 16.dp), maxLines = 3)
        FlowRow(Modifier.padding(top = 28.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Cta(if (busy) "Please wait…" else "Sign in", { submit(false) }, primary = true, padding = 32.dp)
            Cta("Create account", { submit(true) })
            Cta("Back", { app.nav.back() })
        }
        Box(Modifier.padding(top = 14.dp)) { Cta("Forgot password?", { forgot() }) }
        Note("Your IPTV provider’s password is never synced: it stays on each device.")
    }
    FocusFirst(first)
}

// ------------------------------------------------------------------ first sync

@Composable
fun SyncScreen(app: AppState, route: Route.Sync) {
    var steps by remember { mutableStateOf<List<SyncStep>>(emptyList()) }
    // the sync runs to its end
    BackHandler { }
    LaunchedEffect(route) {
        app.services.sync(route.refresh).collect { s ->
            when (s) {
                is SyncState.Running -> steps = s.steps
                SyncState.Done -> {
                    app.changed()
                    if (route.refresh) app.showToast("Catalogue updated")
                    app.nav.reset(Route.Home)
                }
                SyncState.Expired -> app.nav.reset(Route.Expired)
                is SyncState.Failed -> {
                    if (route.refresh) {
                        app.showToast(s.message)
                        app.nav.back()
                    } else {
                        // the first download failed: back to Sign in with the message under the fields, as on the PC
                        app.nav.reset(SyncFailure.signInAgain(app, s.message))
                    }
                }
            }
        }
    }
    AuthBox(centre = true) {
        AuthTitle("Getting your catalogue")
        AuthMeta("This happens once, then once a day in the background.")
        Column(Modifier.padding(top = 24.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            for (s in steps) SyncLine(s)
        }
    }
}

@Composable
private fun SyncLine(s: SyncStep) {
    val done = if (s.total > 0) s.done >= s.total else s.done > 0
    val pct = if (s.total > 0) s.done * 100.0 / s.total else if (s.done > 0) 100.0 else 0.0
    val count = when {
        s.bytes != null && !done -> if (s.bytes < 100 * 1024) "Downloading" else "Downloading · " + String.format(java.util.Locale.US, "%.1f MB", s.bytes / (1024.0 * 1024.0))
        s.waiting && s.done == 0 -> "Waiting"
        s.total == 0 -> ""
        done -> s.total.toString()
        else -> "${s.done} of ${s.total}"
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            T(s.label, Type.Body.copy(fontSize = 17.sp), Modifier.weight(1f), color = if (done) Cinema.Text else Cinema.Muted, maxLines = 1)
            T(count, Type.Body.copy(fontSize = 17.sp), color = if (done) Cinema.Text else Cinema.Muted, maxLines = 1)
        }
        ProgressBar(pct, height = 4.dp)
    }
}

// ------------------------------------------------------------------ account expired

@Composable
fun ExpiredScreen(app: AppState) {
    val text by produceState("") { value = app.services.expiredText() }
    val first = remember { FocusRequester() }
    AuthBox(centre = true) {
        AuthTitle("Your account has expired")
        AuthMeta(text)
        FlowRow(Modifier.padding(top = 28.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Cta("Try again", { app.nav.reset(Route.Sync()) }, primary = true, focusRequester = first)
            Cta("Sign in with another account", { app.nav.reset(Route.Providers) })
        }
    }
    FocusFirst(first)
}
