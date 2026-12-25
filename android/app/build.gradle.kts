// :app — the activity and (from round 2) the screens. Joins :core and :player.
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

/**
 * Puts the title database (title-database/ in the project folder, made by
 * tools/details-files.rs) into the app's assets, as titles/files.json, titles/wikidata and
 * titles/tvmaze (Android unpacks assets named .gz). It says of which day it is. A release stops
 * without it; a debug build without it looks no titles up.
 */
abstract class PackTitlesTask : DefaultTask() {
    @get:OutputDirectory abstract val outDir: DirectoryProperty
    @get:InputFiles abstract val database: ConfigurableFileCollection
    @get:Input abstract val release: Property<Boolean>

    @TaskAction
    fun pack() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        val files = database.files
        val missing = files.firstOrNull { !it.isFile }
        if (release.get() && missing != null) {
            throw GradleException("title-database/${missing.name} is missing. Make it first, in core/: cargo run --release --example details-files")
        }
        out.mkdirs()
        if (missing != null) return
        // the older of the two files' days ("made": "2026-12-25")
        val made = Regex("\"made\"\\s*:\\s*\"([0-9-]+)\"").findAll(files.first { it.name == "files.json" }.readText()).minOfOrNull { it.groupValues[1] }
        logger.lifecycle("Title database made on $made (an old one is fine).")
        for (f in files) f.copyTo(File(out, "titles/${f.name.removeSuffix(".gz")}"), overwrite = true)
    }
}

androidComponents {
    onVariants { variant ->
        val task = tasks.register<PackTitlesTask>("pack${variant.name.replaceFirstChar(Char::uppercase)}Titles") {
            database.from(listOf("files.json", "wikidata.gz", "tvmaze.gz").map { rootProject.file("../title-database/$it") })
            release.set(variant.buildType == "release")
            // so that a release always says of which day its database is
            if (variant.buildType == "release") outputs.upToDateWhen { false }
        }
        variant.sources.assets?.addGeneratedSourceDirectory(task, PackTitlesTask::outDir)
    }
}

android {
    namespace = "app.iptviewer"
    compileSdk {
        version = release(37)
    }

    defaultConfig {
        applicationId = "app.iptviewer"
        minSdk = 24
        targetSdk = 37
        // The Android app's own version: raise it for each Android release, tagged
        // android-vX.Y.Z (the PC and the TV have their own). versionCode follows from it, so
        // every release installs over the one before.
        versionName = "1.3.0"
        versionCode = versionName!!.split(".").map(String::toInt).let { (a, b, c) -> a * 10000 + b * 100 + c }
        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a")
        }
    }

    buildTypes {
        release {
            // installed directly, never through a store: signed with this PC's Android debug key
            signingConfig = signingConfigs.getByName("debug")
            // R8: smaller and faster. The brain's JNI class keeps its name and native methods
            // (core/consumer-rules.pro); Media3, Coil, OkHttp and kotlinx.serialization bring
            // their own rules; proguard-rules.pro has the app's.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    androidResources {
        // the title database is packed already
        noCompress += listOf("titles/wikidata", "titles/tvmaze")
    }

    buildFeatures {
        compose = true
        // Settings › About shows the version
        buildConfig = true
    }

    testOptions {
        // the screen pictures: Robolectric draws the screens on this PC, hidden, no emulator
        unitTests.isIncludeAndroidResources = true
        unitTests.all {
            it.maxHeapSize = "3g"
            it.systemProperty("robolectric.graphicsMode", "NATIVE")
            // ServicesTest: the real brain built for this PC, on the recorded made-up answers
            it.dependsOn(":core:rustHost")
            it.systemProperty("java.library.path", rootProject.file("core/rust/target/release").absolutePath)
            it.systemProperty("iptviewer.fixtures", rootProject.file("../core/tests/fixtures").absolutePath)
        }
    }
}

dependencies {
    implementation(project(":core"))
    implementation(project(":player"))
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.compose.runtime)
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    // fold, hinge and window size information for the phone, foldable and tablet layouts
    implementation(libs.androidx.window)
    implementation(libs.kotlinx.coroutines.android)
    // posters and channel logos from their addresses
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.compose.ui.test.junit4)
    // the empty activity a Compose test draws into
    debugImplementation(libs.compose.ui.test.manifest)
}
