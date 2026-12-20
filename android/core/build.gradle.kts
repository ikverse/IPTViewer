// :core — the shared Rust brain over JNI (rust/), the Kotlin contracts the screens call
// (Brain, Platform), their stand-ins (FakeBrain, the in-memory platform fakes) and the real
// platform parts (AndroidNetwork, FileStorage, KeystoreLoginStore, PickerSettingsFile).
import java.util.Properties
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.serialization)
}

val ndkVersionUsed = "29.0.14206865"
val androidAbis = listOf("arm64-v8a", "armeabi-v7a")

val sdkDir: String = run {
    val p = Properties()
    val f = rootProject.file("local.properties")
    if (f.exists()) f.inputStream().use { p.load(it) }
    p.getProperty("sdk.dir") ?: System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT") ?: ""
}

/** cargo from rustup's folder, so a Gradle started by Android Studio finds it too. */
val cargo: String = run {
    val home = System.getProperty("user.home")
    val exe = if (System.getProperty("os.name").startsWith("Windows")) "cargo.exe" else "cargo"
    val f = File(home, ".cargo/bin/$exe")
    if (f.exists()) f.absolutePath else "cargo"
}

/**
 * Builds the brain for the phone's processors with cargo-ndk into [outDir], which the APK
 * takes its .so files from. Cargo builds only what changed, so an unchanged brain costs a
 * second or two.
 */
abstract class CargoNdkTask : DefaultTask() {
    @get:OutputDirectory abstract val outDir: DirectoryProperty
    @get:Internal abstract val crateDir: DirectoryProperty
    @get:Input abstract val ndkDir: Property<String>
    @get:Input abstract val cargoExe: Property<String>
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val minSdk: Property<Int>
    @get:Inject abstract val exec: ExecOperations

    init {
        // cargo decides what is out of date, so Gradle always asks it
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun build() {
        val out = outDir.get().asFile
        exec.exec {
            workingDir = crateDir.get().asFile
            environment("ANDROID_NDK_HOME", ndkDir.get())
            val args = mutableListOf(cargoExe.get(), "ndk")
            abis.get().forEach { args += listOf("-t", it) }
            args += listOf("-P", minSdk.get().toString(), "-o", out.absolutePath, "build", "--release")
            commandLine(args)
        }
    }
}

val rustAndroid = tasks.register<CargoNdkTask>("rustAndroid") {
    group = "rust"
    description = "Builds the brain (rust/) for arm64-v8a and armeabi-v7a with cargo-ndk."
    outDir.set(layout.buildDirectory.dir("rustJniLibs"))
    crateDir.set(layout.projectDirectory.dir("rust"))
    ndkDir.set("$sdkDir/ndk/$ndkVersionUsed")
    cargoExe.set(cargo)
    abis.set(androidAbis)
    minSdk.set(24)
}

/** The brain built for this PC, loaded by the JVM unit tests (no emulator). */
val rustHost = tasks.register<Exec>("rustHost") {
    group = "rust"
    description = "Builds the brain (rust/) for this PC, for the JVM unit tests."
    workingDir = file("rust")
    commandLine(cargo, "build", "--release")
}

android {
    namespace = "app.iptviewer.core"
    compileSdk {
        version = release(37)
    }
    ndkVersion = ndkVersionUsed

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    testOptions {
        unitTests.all {
            it.dependsOn(rustHost)
            it.systemProperty("java.library.path", file("rust/target/release").absolutePath)
            it.systemProperty("iptviewer.fixtures", rootProject.file("../core/tests/fixtures").absolutePath)
        }
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(rustAndroid, CargoNdkTask::outDir)
    }
}

dependencies {
    api(libs.kotlinx.coroutines.core)
    api(libs.kotlinx.serialization.json)
    // the settings file's picker answers on the main thread (PickerSettingsFile)
    implementation(libs.kotlinx.coroutines.android)
    // the system file picker for Export and Import settings (PickerSettingsFile)
    implementation("androidx.activity:activity:1.13.0")
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
}
