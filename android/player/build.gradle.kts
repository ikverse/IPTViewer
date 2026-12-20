// :player — the video player's contract (Player), a stand-in with a clock (FakePlayer), and
// the real one over Media3 / ExoPlayer (Media3Player) with its Compose surface (VideoSurface).
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "app.iptviewer.player"
    compileSdk {
        version = release(37)
    }

    defaultConfig {
        minSdk = 24
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }
}

dependencies {
    api(libs.kotlinx.coroutines.core)
    // the real player: ExoPlayer and HLS streams (live TS, MKV and MP4 come with ExoPlayer itself)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.exoplayer.hls)
    implementation(libs.media3.ui)
    // the media session: headphone and remote media buttons reach the player through it
    implementation(libs.media3.session)
    // the video surface the player screen places (VideoSurface)
    implementation(libs.compose.runtime)
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    testImplementation(libs.junit)
}
