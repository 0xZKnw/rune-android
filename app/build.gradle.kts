plugins {
    id("com.android.application")
}

android {
    namespace = "tech.rune.android"
    compileSdk = 37
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "tech.rune.android"
        minSdk = 28
        targetSdk = 37
        versionCode = 2
        versionName = "1.0.0"
        // Rune UI and the LFM3 Vulkan engine ship as one ARM64 cdylib.
        ndk { abiFilters += "arm64-v8a" }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging { jniLibs { useLegacyPackaging = false } }
    lint {
        abortOnError = true
        warningsAsErrors = true
        // Versions are pinned for reproducible builds; this first target is Android ARM64.
        disable += setOf("GradleDependency", "AndroidGradlePluginVersion", "ChromeOsAbiSupport", "ObsoleteSdkInt")
    }
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
