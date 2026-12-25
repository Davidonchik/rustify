<#
.SYNOPSIS
Builds, runs and follows the Android app.

.EXAMPLE
scripts/android.ps1 build
scripts/android.ps1 build -Abi arm64-v8a
scripts/android.ps1 run
scripts/android.ps1 log

.NOTES
Tools are found under D:\Dev\Android (set RUSTIFY_ANDROID_ROOT to move it). ANDROID_HOME,
ANDROID_AVD_HOME, GRADLE_USER_HOME and JAVA_HOME are used when they already point somewhere
usable, and are otherwise set for this run only.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet('build', 'run', 'log')]
    [string]$Action = 'build',

    # Default: the ABI of the connected device, else x86_64.
    [ValidateSet('x86_64', 'arm64-v8a')]
    [string]$Abi,

    # Needed only with several devices. Default: ANDROID_SERIAL.
    [string]$Serial = $env:ANDROID_SERIAL,

    # Build the Rust library without optimizations.
    [switch]$DebugRust,

    # log: print what is buffered and return instead of following.
    [switch]$Dump,

    # Build another crate that produces librustify_mobile.so, to test the packaging.
    [string]$CrateManifest,

    [string]$Avd = 'rustify-phone'
)

$ErrorActionPreference = 'Stop'

$AppId = 'io.github.bourdon94m.rustify.mobile'
$Toolchain = '1.98.1'
$NdkVersion = '29.0.14206865'
$MinSdk = 26
$Library = 'librustify_mobile.so'

$repo = Split-Path -Parent $PSScriptRoot
$android = Join-Path $repo 'android'
$jniLibs = Join-Path $android 'app/src/main/jniLibs'
$apk = Join-Path $android 'app/build/outputs/apk/debug/app-debug.apk'

function Invoke-Tool {
    param([string]$What, [string]$Exe, [string[]]$Arguments)
    # Tools write progress to stderr, which must not count as a failure.
    $ErrorActionPreference = 'Continue'
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)." }
}

function Assert-Path {
    param([string]$Path, [string]$Hint)
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing: $Path. $Hint" }
}

function Test-Jdk {
    param([string]$JdkHome)
    if (-not $JdkHome -or -not (Test-Path -LiteralPath (Join-Path $JdkHome 'bin/javac.exe'))) { return $false }
    $release = Join-Path $JdkHome 'release'
    return (Test-Path -LiteralPath $release) -and
        ((Get-Content -LiteralPath $release -Raw) -match 'JAVA_VERSION="(\d+)') -and ([int]$Matches[1] -ge 17)
}

function Initialize-Environment {
    $root = if ($env:RUSTIFY_ANDROID_ROOT) { $env:RUSTIFY_ANDROID_ROOT } else { 'D:\Dev\Android' }
    $script:root = $root

    if (-not ($env:ANDROID_HOME -and (Test-Path -LiteralPath $env:ANDROID_HOME))) {
        $env:ANDROID_HOME = Join-Path $root 'Sdk'
    }
    $env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
    if (-not $env:ANDROID_AVD_HOME) { $env:ANDROID_AVD_HOME = Join-Path $root 'avd' }
    if (-not $env:GRADLE_USER_HOME) { $env:GRADLE_USER_HOME = Join-Path $root 'gradle' }

    $script:adb = Join-Path $env:ANDROID_HOME 'platform-tools/adb.exe'
    Assert-Path $script:adb 'Install the SDK package "platform-tools" with sdkmanager.'
}

function Initialize-BuildTools {
    if (-not (Test-Jdk $env:JAVA_HOME)) {
        $env:JAVA_HOME = 'C:\Program Files\Java\jdk-17'
        if (-not (Test-Jdk $env:JAVA_HOME)) { throw 'No JDK 17 or newer found. Set JAVA_HOME to one.' }
    }
    $env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME "ndk/$NdkVersion"
    Assert-Path $env:ANDROID_NDK_HOME "Install the SDK package `"ndk;$NdkVersion`" with sdkmanager."

    foreach ($tool in 'cargo', 'rustup') {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not on PATH. Install rustup." }
    }
    if (-not (Get-Command 'cargo-ndk' -ErrorAction SilentlyContinue)) {
        throw "cargo-ndk is missing: cargo +$Toolchain install cargo-ndk --locked"
    }
    $installed = & rustup target list --installed --toolchain $Toolchain
    if ($LASTEXITCODE -ne 0) { throw "Rust $Toolchain is missing: rustup toolchain install $Toolchain" }
    $script:rustTargets = $installed
}

# Serials of the devices that are ready for adb commands.
function Get-Devices {
    $lines = & $adb devices
    if ($LASTEXITCODE -ne 0) { throw 'adb devices failed.' }
    foreach ($line in $lines) {
        if ($line -match '^(\S+)\s+device$') { $Matches[1] }
        elseif ($line -match '^(\S+)\s+unauthorized$') {
            Write-Warning "$($Matches[1]) is unauthorized: accept the USB debugging prompt on the phone."
        }
    }
}

# The device to use, or nothing when none is connected.
function Select-Device {
    $devices = @(Get-Devices)
    if ($Serial) {
        if ($devices -notcontains $Serial) { throw "Device $Serial is not connected." }
        return $Serial
    }
    if ($devices.Count -gt 1) { throw "Several devices are connected ($($devices -join ', ')): pass -Serial." }
    if ($devices.Count -eq 1) { return $devices[0] }
}

function Get-DeviceAbi {
    param([string]$Device)
    $list = "$(& $adb -s $Device shell getprop ro.product.cpu.abilist)".Trim()
    if ($LASTEXITCODE -ne 0) { throw "Cannot read the ABI of $Device." }
    foreach ($candidate in $list -split ',') {
        if ($candidate -in 'x86_64', 'arm64-v8a') { return $candidate }
    }
    throw "$Device supports only '$list'; this script builds x86_64 and arm64-v8a."
}

function Build-App {
    param([string]$TargetAbi)
    Initialize-BuildTools
    $triple = @{ 'x86_64' = 'x86_64-linux-android'; 'arm64-v8a' = 'aarch64-linux-android' }[$TargetAbi]
    if ($rustTargets -notcontains $triple) { throw "Run: rustup target add $triple --toolchain $Toolchain" }

    $cargoArgs = @("+$Toolchain", 'ndk', '-t', $TargetAbi, '-P', "$MinSdk", '-o', $jniLibs)
    if ($CrateManifest) {
        Assert-Path $CrateManifest 'Check -CrateManifest.'
        $manifest = (Resolve-Path -LiteralPath $CrateManifest).Path
        $cargoArgs += @('--manifest-path', $manifest, 'build', '--lib')
    } else {
        Assert-Path (Join-Path $repo 'crates/rustify-mobile/Cargo.toml') 'This checkout has no mobile crate yet.'
        $cargoArgs += @('build', '--lib', '-p', 'rustify-mobile')
    }
    if (-not $DebugRust) { $cargoArgs += '--release' }

    # A library left from an earlier build, or for another ABI, must not end up in the APK.
    if (Test-Path -LiteralPath $jniLibs) { Remove-Item -LiteralPath $jniLibs -Recurse -Force }

    Write-Host "== cargo ndk ($TargetAbi)"
    Push-Location $repo
    try { Invoke-Tool 'The Rust build' 'cargo' $cargoArgs } finally { Pop-Location }

    $so = Join-Path $jniLibs "$TargetAbi/$Library"
    Assert-Path $so "The crate must be a cdylib named rustify_mobile."

    # The C++ runtime is not part of Android: ship it when the library links to it.
    $readelf = Join-Path $env:ANDROID_NDK_HOME 'toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-readelf.exe'
    $needed = & $readelf --needed-libs $so
    if ($LASTEXITCODE -ne 0) { throw 'llvm-readelf failed.' }
    if ("$needed" -match 'libc\+\+_shared\.so') {
        $sysroot = Join-Path $env:ANDROID_NDK_HOME 'toolchains/llvm/prebuilt/windows-x86_64/sysroot/usr/lib'
        Copy-Item -LiteralPath (Join-Path $sysroot "$triple/libc++_shared.so") -Destination (Split-Path -Parent $so) -Force
    }

    Write-Host '== gradle assembleDebug'
    Invoke-Tool 'The Gradle build' (Join-Path $android 'gradlew.bat') @('-p', $android, '--console=plain', 'assembleDebug')
    Assert-Path $apk 'Gradle reported success but produced no APK.'
    Write-Host "APK: $apk"
}

function Start-Phone {
    $emulator = Join-Path $env:ANDROID_HOME 'emulator/emulator.exe'
    Assert-Path $emulator 'Install the SDK package "emulator" with sdkmanager.'
    Assert-Path (Join-Path $env:ANDROID_AVD_HOME "$Avd.ini") "Create the AVD '$Avd' with avdmanager."

    $logs = Join-Path $root 'logs'
    New-Item -ItemType Directory -Force -Path $logs | Out-Null
    $out = Join-Path $logs 'emulator.out.log'
    $err = Join-Path $logs 'emulator.err.log'

    Write-Host "== starting the emulator $Avd"
    $process = Start-Process -FilePath $emulator -ArgumentList @('-avd', $Avd) -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError $err

    $deadline = (Get-Date).AddMinutes(5)
    while ((Get-Date) -lt $deadline) {
        if ($process.HasExited) { throw "The emulator stopped. See $out and $err." }
        $device = @(Get-Devices) | Where-Object { $_ -like 'emulator-*' } | Select-Object -First 1
        if ($device -and "$(& $adb -s $device shell getprop sys.boot_completed)".Trim() -eq '1') { return $device }
        Start-Sleep -Seconds 2
    }
    throw "The emulator did not boot in 5 minutes. See $out and $err."
}

try {
    Initialize-Environment
    $device = Select-Device

    if ($Action -eq 'log') {
        if (-not $device) { throw 'No device is connected.' }
        $package = "$(& $adb -s $device shell pm list packages -U $AppId)"
        if ($package -notmatch "package:$([regex]::Escape($AppId))\s+uid:(\d+)") {
            throw "$AppId is not installed on $device. Run: scripts/android.ps1 run"
        }
        # By user id, so that lines survive a restart of the app.
        $logArgs = @('-s', $device, 'logcat', "--uid=$($Matches[1])")
        if ($Dump) { $logArgs += '-d' }
        Invoke-Tool 'adb logcat' $adb $logArgs
        exit 0
    }

    if (-not $Abi) { $Abi = if ($device) { Get-DeviceAbi $device } else { 'x86_64' } }
    Build-App $Abi
    if ($Action -eq 'build') { exit 0 }

    if (-not $device) { $device = Start-Phone }
    $deviceAbis = "$(& $adb -s $device shell getprop ro.product.cpu.abilist)".Trim() -split ','
    if ($deviceAbis -notcontains $Abi) { throw "$device cannot run $Abi (it supports $($deviceAbis -join ', '))." }

    Write-Host "== installing on $device"
    Invoke-Tool 'adb install' $adb @('-s', $device, 'install', '-r', $apk)

    Write-Host '== launching'
    $started = & $adb -s $device shell am start -S -W -n "$AppId/.MainActivity"
    $started | Write-Host
    # "Status: timeout" means no window in time; a crashing process can outlive the check below.
    if ($LASTEXITCODE -ne 0 -or "$started" -notmatch 'Status: ok') {
        throw 'The activity did not start. See: scripts/android.ps1 log -Dump'
    }
    Start-Sleep -Seconds 2
    if (-not "$(& $adb -s $device shell pidof $AppId)".Trim()) {
        throw 'The app started and then exited. See: scripts/android.ps1 log -Dump'
    }
    Write-Host 'Running. Follow its log with: scripts/android.ps1 log'
    exit 0
} catch {
    [Console]::Error.WriteLine("android.ps1: $($_.Exception.Message)")
    exit 1
}
