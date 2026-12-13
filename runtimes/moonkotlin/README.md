# MoonKotlin

An Android library that runs Sheprd's interactive Luau components. It embeds
the Luau VM through JNI and returns typed Kotlin trees and effects. The
host app draws the trees. Sheprd's Compose views and chat client stay in
Sheprd. This runtime supports the `@sheprd/ui` component API and its
`@herdr/ui` alias. It cannot load a full Moonframe desktop profile.

## Build

From the monorepo root, run

```sh
just kotlin-test
just kotlin-build
```

Use JDK 21, Android SDK 36, NDK 27.3.13750724 and CMake 3.31.5. Set
`JAVA_HOME` and `ANDROID_HOME`, or configure `sdk.dir` in this directory's
ignored `local.properties`. The root recipes can also find a mise installation
of Temurin 21 and common SDK locations. The Gradle wrapper can run directly
in this directory with `./gradlew testDebugUnitTest assembleRelease`.

The tests build the native VM for the host and run it on the JVM without
a device. The Android archive at `build/outputs/aar/moonkotlin-release.aar`
includes the component kit and native libraries for arm64-v8a, armeabi-v7a,
x86 and x86_64. The minimum Android API is 29. Apps consuming the AAR as a
file must also supply `org.jetbrains.kotlinx:kotlinx-serialization-json`
at the version in [the Gradle catalog](gradle/libs.versions.toml).

## Using the runtime

Create a [ComponentWorker](src/main/kotlin/org/sheprd/luau/ComponentWorker.kt)
and call `load(owner, run, source)` with a unique run number per load. Its
callbacks run on the worker thread. Dispatch updates to the UI thread and
discard results from stale run numbers. Draw the
[Node](src/main/kotlin/org/sheprd/luau/Node.kt) from `Shown.Drawn` and
forward control messages through `send`. Use `show` to limit timers to
visible components, `drop` to release one component, and `close` when the
host shuts down. The worker tests include a
[counter example](src/test/kotlin/org/sheprd/luau/ComponentWorkerTests.kt).

[kit.luau](design/components/kit.luau) defines the sandbox's component
API. [Recorded fixtures](design/components/fixtures) pair Luau sources
with JSON views, messages and effects. The VM itself is built from the
[same sources as MoonSwift](../moonswift/Packages/MoonKit/Sources/CLuau).
Update both runtimes together with MoonSwift's vendor script and test both.

## Origin

Extracted from [Sheprd's Android core-luau module](https://github.com/sheprd-labs/sheprd/tree/dac82b02492ae5b2c191093efe1e68bf084683a5/android/core-luau)
and [shared component kit](https://github.com/sheprd-labs/sheprd/tree/dac82b02492ae5b2c191093efe1e68bf084683a5/design/components).
The Kotlin package and JNI symbols retain their original names. The build
now runs outside the Sheprd app, reuses the shared VM and packages the
runtime notices. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
