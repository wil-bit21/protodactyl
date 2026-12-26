plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
    `maven-publish`
}

group = "dev.protodactyl"
version = libs.versions.protodactylCompose.get()

android {
    namespace = "dev.protodactyl.compose"
    compileSdk = libs.versions.compileSdk.get().toInt()
    defaultConfig {
        minSdk = libs.versions.minSdk.get().toInt()
        buildConfigField("String", "ADAPTER_VERSION", "\"${libs.versions.protodactylCompose.get()}\"")
        buildConfigField("String", "ROBOLECTRIC_VERSION", "\"${libs.versions.robolectric.get()}\"")
    }
    buildFeatures { buildConfig = true }
    publishing { singleVariant("release") }
    testOptions { unitTests { isIncludeAndroidResources = true } }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    api(platform(libs.compose.bom))
    api(libs.compose.ui)
    api(libs.compose.foundation)
    api(libs.compose.ui.test.junit4)
    api(libs.robolectric)
    api(libs.junit)
    api(libs.androidx.test.ext.junit)
    testImplementation(libs.compose.material3)
    debugImplementation(libs.compose.ui.test.manifest)
}

tasks.withType<Test> {
    maxHeapSize = "1g"
}

afterEvaluate {
    publishing {
        publications {
            create<MavenPublication>("release") {
                groupId = "dev.protodactyl"
                artifactId = "protodactyl-compose"
                version = libs.versions.protodactylCompose.get()
                from(components["release"])
            }
        }
    }
}
