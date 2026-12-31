param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [int]$TimeoutSeconds = 120,
    [switch]$Setup
)

$ErrorActionPreference = 'Stop'
$exe = [IO.Path]::GetFullPath($ExePath)
$log = [IO.Path]::ChangeExtension($exe, '.log')
$kind = if ($Setup) { 'Setup' } else { 'portable' }

if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "$kind executable not found: $exe"
}
if (Test-Path -LiteralPath $log) {
    Remove-Item -LiteralPath $log -Force
}

# Exercise the normal beside-the-executable path; do not redirect the log for
# this test. The debug-only switch closes after the first completed UI frame.
$env:RUSTIFY_SMOKE_TEST = '1'
$env:RUSTIFY_LOG = $null
$env:RUSTIFY_LOG_REDIRECT = $null
$process = $null

try {
    $process = Start-Process `
        -FilePath $exe `
        -WorkingDirectory ([IO.Path]::GetDirectoryName($exe)) `
        -PassThru

    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    while (-not $process.HasExited) {
        if ([DateTime]::UtcNow -ge $deadline) {
            throw "Rustify did not finish the smoke test within $TimeoutSeconds seconds"
        }
        Start-Sleep -Milliseconds 250
    }

    $exitCode = $process.ExitCode
    if (-not (Test-Path -LiteralPath $log -PathType Leaf)) {
        throw "Rustify exited with code $exitCode but did not create $log"
    }

    $text = [IO.File]::ReadAllText($log)
    $required = if ($Setup) {
        @(
            'diagnostics initialized',
            'program started',
            'graphics ready:',
            'setup smoke test: first UI frame reached; closing',
            'program ended'
        )
    } else {
        @(
            'diagnostics initialized',
            'program started',
            'opening the main window and graphics renderer',
            'graphics ready:',
            'first UI frame completed',
            'smoke test: first UI frame reached; closing',
            'program ended'
        )
    }
    foreach ($marker in $required) {
        if (-not $text.Contains($marker)) {
            throw "Smoke log is missing required stage '$marker'"
        }
    }

    $failures = @('PANIC on thread', 'Windows native exception', 'startup error:')
    foreach ($marker in $failures) {
        if ($text.Contains($marker)) {
            throw "Smoke log contains failure marker '$marker'"
        }
    }
    if ($exitCode -ne 0) {
        throw "Rustify exited with code $exitCode"
    }

    Write-Output "Windows $kind smoke test passed: $exe"
    Write-Output "$kind diagnostic log: $log"
}
catch {
    Write-Output "Windows $kind smoke test failed for $exe"
    if (Test-Path -LiteralPath $log -PathType Leaf) {
        Write-Output "--- last 100 log lines ---"
        Get-Content -LiteralPath $log -Tail 100
        Write-Output "--- end log tail ---"
    }
    throw
}
finally {
    if ($null -ne $process -and -not $process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
    $env:RUSTIFY_SMOKE_TEST = $null
    $env:RUSTIFY_LOG = $null
    $env:RUSTIFY_LOG_REDIRECT = $null
}
