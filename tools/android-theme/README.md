# android theme oracle

opt-in fixture reproduction for Android revision `28d5bc57c3461da79d778c4376b5eb223ba5faae`
normal cargo builds and tests use only the checked-in Rust tables and CSV
they never invoke this tool or require Java, network, an Android checkout or ignored docs

## run

requires bash, curl, unzip, sha256sum, realpath, awk, sed, grep and an existing JDK 17 or newer
no package installation or system configuration changes are performed
provide the pinned upstream source checkout or unpacked archive explicitly
the relevant source files are verified against `source.sha256` before extraction

```sh
JDK=/path/to/jdk bash tools/android-theme/run.sh \
  /path/to/Pitchee-Android-28d5bc57c3461da79d778c4376b5eb223ba5faae \
  /path/outside/repository/oracle-output \
  /path/outside/repository/oracle-cache
```

`JDK` falls back to `JAVA_HOME`, then `java` on `PATH`
the optional cache argument defaults to `${XDG_CACHE_HOME:-$HOME/.cache}/pitchee-android-theme`
source, output and cache paths may contain spaces
output and cache must be outside this repository, including symlink-resolved paths
use a fresh output directory for each audit and keep cache/output directories private
the tool writes generated source, extracted jars, compiled output, CSV and luminance diagnostics there
it never replaces the checked-in fixture

`fetch.sh [cache-dir]` supports downloading separately
`extract.sh source-root output-dir` supports inspecting extraction without Java or downloads
downloads use explicit Google Maven and Maven Central URLs in `fetch.sh`
each cached or downloaded artifact is SHA-256 verified before extraction or execution
the four extracted `classes.jar` files are separately verified against `jars.sha256`
compiler and runtime classpaths enumerate only those pinned jars, with no wildcard cache execution

## exact inputs and boundary

- Compose BOM `2026.09.00`, Android graphics/util/runtime `1.12.1`, Android Material3 `1.4.0`
- Kotlin compiler/stdlib/script-runtime/daemon `2.2.10`, reflect `1.6.10`, coroutines `1.8.0`
- AndroidX collection-jvm `1.4.2` and JetBrains annotations `13.0`
- JVM target 11, matching upstream compile options

`extract.sh` takes `PitcheeTheme.kt` ranges 25–99, 116–167 and 345–449 unchanged
it takes `PitcheeThemes.kt` lines 12–96, removing only the Android `labelRes` parameter and arguments
it adds graphics/Material3 imports and `Main.fragment.kt`, which enumerates all 48 scheme roles
the extracted ranges contain no file-header legal notices
the Android code remains GPL-3.0-only, with upstream license and notices linked in `THIRD_PARTY.md`

`oracle.sha256` verifies the complete extracted source against the original research oracle
there is no replacement Color, lerp, luminance, half-float or ColorScheme implementation
actual published Android Compose bytecode performs all color math and scheme default inheritance
`surfaceTint` keeps the coral base primary across every palette
the twelve fixed accent roles keep Material3 defaults across all twelve combinations

the run ends with a byte comparison to the unchanged independent 576-row fixture
`fixture.sha256` pins that CSV including raw packed Compose values
the expected fixture hash is `41f938ef10518e0eced30837783797f73e7021dc23e46ab365770d82b5338082`
the generated source hash is `ca309626183f5bee12376254f0e413dba64ab723f9a9df6a2df8ef4b103dacbf`

these are exact outputs of unchanged pinned expressions calling BOM-selected published artifacts
full Android app Gradle resolution, an APK build, Android instrumentation and screenshot testing were not run
transitive overrides in a fully resolved Android app could select different artifact versions
the research oracle matched JDK 17 and 25 for this finite input set, not every Android/libm environment
no Java or Compose binaries are redistributed here, retain upstream artifact licenses if distributing them
