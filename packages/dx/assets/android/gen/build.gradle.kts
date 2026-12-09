buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        // Pinned by `agpVersion` (e.g. `-PagpVersion=9.4.1` or `gradle.properties`); defaults to AGP 9.5.3.
        classpath("com.android.tools.build:gradle:${findProperty("agpVersion") ?: "9.5.3"}")
    }
}

allprojects {
    repositories {
        google()
        mavenCentral()
    }
}

subprojects {
    plugins.withId("com.android.library") {
        extensions.configure<com.android.build.api.dsl.LibraryExtension> {
            buildFeatures.buildConfig = true
        }
    }
}

tasks.register("clean").configure {
    delete("build")
}

