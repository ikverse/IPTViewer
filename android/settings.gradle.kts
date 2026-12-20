// IPTViewer for Android phones, foldables, tablets and (later) Google TV: one project, one APK.
// How the parts fit: docs/android-google-tv.md, "How the Android parts fit".
pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "IPTViewer"
include(":core", ":player", ":app")
