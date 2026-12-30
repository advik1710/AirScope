import java.util.Properties
import javax.inject.Inject

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The signing key stays outside the repository. Without it, release builds are left unsigned.
val signing = Properties().apply {
    rootProject.file("keystore.properties").takeIf { it.exists() }?.inputStream()?.use { load(it) }
}

android {
    namespace = "io.github.advik1710.airscope"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "io.github.advik1710.airscope"
        minSdk = 26
        targetSdk = 35
        versionCode = 4
        versionName = "0.4.0"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }
    signingConfigs {
        if (!signing.isEmpty) create("release") {
            storeFile = file(signing.getProperty("storeFile"))
            storePassword = signing.getProperty("storePassword")
            keyAlias = signing.getProperty("keyAlias")
            keyPassword = signing.getProperty("keyPassword")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.findByName("release")
        }
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // Compressed map libraries keep the download small.
    packaging { jniLibs { useLegacyPackaging = true } }
}

// Photos, airports and fonts are shared with the website and the Windows app instead of being copied here.
abstract class SharedAssets : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.NAME_ONLY) abstract val files: ConfigurableFileCollection
    @get:OutputDirectory abstract val output: DirectoryProperty
    @get:Inject abstract val fileSystem: FileSystemOperations

    @TaskAction fun copy() {
        fileSystem.sync {
            from(files)
            into(output)
        }
    }
}

val repository = rootDir.parentFile
val sharedAssets = tasks.register<SharedAssets>("sharedAssets") {
    files.from(fileTree(repository.resolve("assets/aircraft")) { include("*.webp") })
    files.from(fileTree(repository.resolve("assets/airports")) { include("*.json") })
    files.from(fileTree(repository.resolve("desktop/assets")) { include("*.ttf", "type-photos.json") })
}
androidComponents {
    onVariants { it.sources.assets?.addGeneratedSourceDirectory(sharedAssets, SharedAssets::output) }
}

tasks.withType<Test>().configureEach { inputs.files(fileTree(repository.resolve("tests/fixtures")), fileTree(repository.resolve("assets/airports"))) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
    // The default edition only installs on phones with Vulkan. This one works on every phone the app supports.
    implementation("org.maplibre.gl:android-sdk-opengl:13.8.1")
    // The version MapLibre uses.
    implementation("com.squareup.okhttp3:okhttp:4.12.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
}
