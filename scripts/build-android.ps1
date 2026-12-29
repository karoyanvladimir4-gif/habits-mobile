#requires -Version 5.1
<#
.SYNOPSIS
    Builds the signed Habits for Android APK(s) in release mode.

.DESCRIPTION
    Uses cargo-apk2 (pure Rust + Android NDK, no Gradle) and produces a small
    APK for 64-bit ARM phones (arm64-v8a):
        dist\habits-mobile-arm64-v8a.apk

    (Slint's Skia renderer only ships prebuilt binaries for arm64 Android, so
    armeabi-v7a / x86 builds are not provided.)

    The script finds the JDK, Android SDK and NDK automatically from the
    environment (JAVA_HOME, ANDROID_HOME, ANDROID_NDK_ROOT), from an Android
    Studio installation, or from C:\AndroidDev (set ANDROID_DEV_ROOT to use a
    different tools folder). See README.md for one-time setup.

.PARAMETER Abi
    arm64 or all (both mean the same: the arm64-v8a APK).

.PARAMETER Debug
    Build debug APKs instead of the size-optimised release APKs.

.PARAMETER Install
    Also install the built APK on the connected device via adb.
#>
param(
    [ValidateSet('arm64', 'all')]
    [string]$Abi = 'all',
    [switch]$Debug,
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
$sourceRoot = Split-Path -Parent $PSScriptRoot
Set-Location $sourceRoot

# aapt2 (Android resource compiler) cannot open directories whose path contains
# non-ASCII characters. When the project lives under such a path (for example
# with Cyrillic folder names), mirror the sources to an ASCII scratch folder
# (C:\hm_mobile_build by default), build there and copy the APKs back into
# dist\. The scratch folder also keeps the multi-gigabyte target\ directory
# outside the project tree.
$root = $sourceRoot
$mirror = $null
if ($sourceRoot -match '[^\x00-\x7F]') {
    $mirror = Join-Path $env:SystemDrive 'hm_mobile_build'
    Write-Host "Project path contains non-ASCII characters; using build folder $mirror"
    New-Item -ItemType Directory -Force -Path $mirror | Out-Null
    & robocopy $sourceRoot $mirror /MIR /XD target dist .git /XF '*.log' /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Cannot mirror sources to $mirror (robocopy exit code $LASTEXITCODE)" }
    # robocopy preserves the original modification time. If a file was edited
    # after the previous mirror copy but before the previous APK was linked,
    # Cargo would see the old artifact as "newer" and silently reuse stale
    # generated Slint code / Rust objects. Touch the mirrored workspace sources
    # so every build compiles the current content (dependencies stay cached).
    $now = Get-Date
    Get-ChildItem -Path $mirror -Recurse -File -Include *.rs,*.slint,*.toml,*.sql,*.tsv |
        Where-Object { $_.FullName -notmatch '\\target\\' } |
        ForEach-Object { $_.LastWriteTime = $now }
    $root = $mirror
    Set-Location $root
}

function Find-Jdk {
    $candidates = @()
    if ($env:JAVA_HOME) { $candidates += $env:JAVA_HOME }
    foreach ($base in @($env:ANDROID_DEV_ROOT, 'C:\AndroidDev')) {
        if ($base -and (Test-Path "$base\jdk")) {
            $candidates += (Get-ChildItem "$base\jdk" -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
        }
    }
    $candidates += 'C:\Program Files\Android\Android Studio\jbr'
    $candidates += (Get-ChildItem 'C:\Program Files\Eclipse Adoptium' -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    $candidates += (Get-ChildItem 'C:\Program Files\Java' -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    foreach ($jdk in $candidates) {
        $javac = Join-Path $jdk 'bin\javac.exe'
        if (-not (Test-Path $javac)) { continue }
        $line = (& $javac -version 2>&1 | Out-String).Trim()
        if ($line -match 'javac\s+(\d+)' -and [int]$Matches[1] -ge 17) { return (Resolve-Path $jdk).Path }
    }
    return $null
}

function Find-Sdk {
    $candidates = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, "$env:LOCALAPPDATA\Android\Sdk")
    foreach ($base in @($env:ANDROID_DEV_ROOT, 'C:\AndroidDev')) {
        if ($base) { $candidates += "$base\sdk" }
    }
    foreach ($sdk in $candidates) {
        if ($sdk -and (Test-Path "$sdk\platforms") -and (Test-Path "$sdk\build-tools")) { return (Resolve-Path $sdk).Path }
    }
    return $null
}

function Find-Ndk([string]$sdk) {
    $candidates = @($env:ANDROID_NDK_ROOT, $env:ANDROID_NDK_HOME)
    if ($sdk -and (Test-Path "$sdk\ndk")) {
        $candidates += (Get-ChildItem "$sdk\ndk" -Directory | Sort-Object Name -Descending | ForEach-Object { $_.FullName })
    }
    foreach ($ndk in $candidates) {
        if ($ndk -and (Test-Path "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin\clang.exe")) { return (Resolve-Path $ndk).Path }
    }
    return $null
}

Write-Host '[1/4] Locating toolchain...'
$jdk = Find-Jdk
if (-not $jdk) { throw 'JDK 17+ not found. Install one (e.g. Temurin 17) and set JAVA_HOME. See README.md.' }
$sdk = Find-Sdk
if (-not $sdk) { throw 'Android SDK not found. Install command-line tools, platform 36 and build-tools 36, then set ANDROID_HOME. See README.md.' }
$ndk = Find-Ndk $sdk
if (-not $ndk) { throw 'Android NDK r30+ not found. Install it under <sdk>\ndk or set ANDROID_NDK_ROOT. See README.md.' }

$env:JAVA_HOME = $jdk
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:ANDROID_NDK_ROOT = $ndk
$env:ANDROID_NDK_HOME = $ndk
# Make sure the JDK and platform-tools win over any old Java on PATH.
$env:PATH = "$jdk\bin;$sdk\platform-tools;$env:PATH"
Write-Host "  JDK: $jdk"
Write-Host "  SDK: $sdk"
Write-Host "  NDK: $ndk"

Write-Host '[2/4] Checking Rust targets and cargo-apk2...'
$targets = @('aarch64-linux-android')
$installed = (& rustup target list --installed) -split '\s+'
foreach ($target in $targets) {
    if ($installed -notcontains $target) {
        Write-Host "  adding Rust target $target"
        & rustup target add $target
        if ($LASTEXITCODE -ne 0) { throw "rustup target add $target failed" }
    }
}
if (-not (Get-Command cargo-apk2 -ErrorAction SilentlyContinue)) {
    Write-Host '  cargo-apk2 is missing, installing it (cargo install cargo-apk2 --locked)...'
    & cargo install cargo-apk2 --locked
    if ($LASTEXITCODE -ne 0) { throw 'cargo install cargo-apk2 failed' }
}

Write-Host '[3/4] Building APK(s)...'
$matrix = @{
    arm64 = @{ Triple = 'aarch64-linux-android';   AbiName = 'arm64-v8a' }
}
$selected = @('arm64')
$profile = if ($Debug) { 'debug' } else { 'release' }
New-Item -ItemType Directory -Force -Path "$root\dist" | Out-Null

foreach ($key in $selected) {
    $triple = $matrix[$key].Triple
    $abiName = $matrix[$key].AbiName
    Write-Host "  -> $abiName ($triple, $profile)"
    $cargoArgs = @('apk2', 'build', '-p', 'habits-mobile', '--lib', '--target', $triple)
    if (-not $Debug) { $cargoArgs += '--release' }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo apk2 build failed for $triple" }

    # cargo-apk2 writes the APK to target\<profile>\apk\; some versions add the
    # target triple in between, so check both locations and fall back to a search.
    $apkCandidates = @(
        (Join-Path $root "target\$profile\apk\habits-mobile.apk"),
        (Join-Path $root "target\$triple\$profile\apk\habits-mobile.apk")
    )
    $apk = $apkCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $apk) {
        $apk = Get-ChildItem (Join-Path $root "target\$triple\$profile") -Recurse -Filter 'habits-mobile.apk' -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $apk -or -not (Test-Path $apk)) { throw "APK not found for $triple" }

    $dest = Join-Path $root "dist\habits-mobile-$abiName.apk"
    Copy-Item $apk $dest -Force
    $sizeMb = [math]::Round((Get-Item $dest).Length / 1MB, 2)
    Write-Host "  saved dist\habits-mobile-$abiName.apk ($sizeMb MB)"

    if ($Install) {
        $adb = Join-Path $sdk 'platform-tools\adb.exe'
        & $adb install -r $dest
        if ($LASTEXITCODE -ne 0) { throw "adb install failed for $dest" }
    }
}

if ($mirror) {
    New-Item -ItemType Directory -Force -Path "$sourceRoot\dist" | Out-Null
    Copy-Item "$mirror\dist\*.apk" "$sourceRoot\dist\" -Force
    Write-Host "APK(s) copied to $sourceRoot\dist"
}
Write-Host '[4/4] Done. APK(s) are in dist\.'
