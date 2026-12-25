package app.iptviewer

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.os.OutcomeReceiver
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import androidx.window.layout.WindowLayoutInfo
import android.content.Context
import app.iptviewer.core.RustBrain
import app.iptviewer.core.platform.AndroidNetwork
import app.iptviewer.core.platform.FileStorage
import app.iptviewer.core.platform.KeystoreLoginStore
import app.iptviewer.core.platform.PickerSettingsFile
import app.iptviewer.player.Media3Player
import app.iptviewer.player.VideoSurface
import app.iptviewer.services.RealServices
import app.iptviewer.services.Updater
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import app.iptviewer.ui.layout.Hinge
import app.iptviewer.ui.layout.Posture

/**
 * What the app runs on, made once per process so turning or folding never loses it: the shared
 * Rust brain, the Media3 player, the network, the app's private files and the Keystore login
 * store. The stand-ins (FakeServices) are only for the screen pictures and tests.
 */
object AppGraph {
    @Volatile
    private var made: RealServices? = null

    fun services(context: Context): RealServices = made ?: synchronized(this) {
        made ?: run {
            val app = context.applicationContext
            val player = Media3Player(app)
            val storage = FileStorage(app)
            RealServices(
                brain = RustBrain.create(),
                player = player,
                network = AndroidNetwork(app),
                storage = storage,
                logins = KeystoreLoginStore(app),
                filesRoot = File(app.filesDir, "iptviewer"),
                scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
                version = BuildConfig.VERSION_NAME,
                trackPreferences = { player.preferences = it },
                // the screen draws the subtitle line itself, in the app's font and text size
                videoSurface = { m -> VideoSurface(player, m, subtitles = null) },
                // packed by app/build.gradle.kts (a build made without the database has none)
                titles = if (app.assets.list("titles").isNullOrEmpty()) null else { name -> app.assets.open("titles/$name") },
            ).also { made = it }
        }
    }
}

/** Auto update (services/Updater.kt), made once per process; it looks once a day. */
object UpdateGraph {
    @Volatile
    private var made: Updater? = null

    fun updater(context: Context): Updater = made ?: synchronized(this) {
        made ?: run {
            val player = AppGraph.services(context).player as? Media3Player
            Updater(
                context = context.applicationContext,
                scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
                current = BuildConfig.VERSION_NAME,
                currentCode = BuildConfig.VERSION_CODE.toLong(),
                enabled = !BuildConfig.DEBUG,
                playing = { player?.isPlaying?.value == true },
            ).also {
                made = it
                it.startDaily()
            }
        }
    }
}

/** The fold or hinge in the window, if any, as the layouts need it. */
fun postureOf(info: WindowLayoutInfo): Posture {
    val f = info.displayFeatures.filterIsInstance<FoldingFeature>().firstOrNull() ?: return Posture.Flat
    val b = f.bounds
    return Posture(
        Hinge(
            bounds = Rect(b.left.toFloat(), b.top.toFloat(), b.right.toFloat(), b.bottom.toFloat()),
            horizontal = f.orientation == FoldingFeature.Orientation.HORIZONTAL,
            halfOpened = f.state == FoldingFeature.State.HALF_OPENED,
            separating = f.isSeparating,
        ),
    )
}

/**
 * The app's one activity. Size, fold and keyboard changes are handled without a restart
 * (AndroidManifest.xml), so the screen, scroll place, focus and playback stay.
 */
class MainActivity : ComponentActivity() {
    /** Export and Import settings: the system file picker (made before the activity starts). */
    private val settingsFile = PickerSettingsFile(this)

    /** F and Esc in a resizable (desktop or freeform) window: full screen and back, as on the PC. */
    private val window = object : WindowControl {
        private var on = false
        override val available get() = Build.VERSION.SDK_INT >= 34 && isInMultiWindowMode
        override val fullScreen get() = on && available

        override fun toggle() {
            if (Build.VERSION.SDK_INT < 34 || !isInMultiWindowMode) return
            val enter = !on
            requestFullscreenMode(
                if (enter) Activity.FULLSCREEN_MODE_REQUEST_ENTER else Activity.FULLSCREEN_MODE_REQUEST_EXIT,
                object : OutcomeReceiver<Void, Throwable> {
                    override fun onResult(result: Void?) { on = enter }
                    override fun onError(error: Throwable) {}
                },
            )
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val services = AppGraph.services(this)
        services.settingsFile = settingsFile
        setContent {
            var posture by remember { mutableStateOf(Posture.Flat) }
            LaunchedEffect(Unit) {
                WindowInfoTracker.getOrCreate(this@MainActivity).windowLayoutInfo(this@MainActivity).collect { posture = postureOf(it) }
            }
            App(services, posture, exit = { finish() }, window = window, updater = UpdateGraph.updater(this@MainActivity))
        }
    }

    override fun onDestroy() {
        val services = AppGraph.services(this)
        if (services.settingsFile === settingsFile) services.settingsFile = null
        // leaving the app (not turning or folding it): the stream stops; the brain and player
        // stay for the process, ready if the app is opened again
        if (isFinishing) services.player.stop()
        super.onDestroy()
    }
}
