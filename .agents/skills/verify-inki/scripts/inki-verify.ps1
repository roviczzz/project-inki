param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet("doctor", "launch", "cleanup")]
    [string]$Action,

    [string]$RunId = "default",
    [string]$SeedDir = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..\..")).Path
$BinaryPath = Join-Path $RepoRoot "target\verify\debug\inki.exe"
$StateDir = Join-Path $RepoRoot "target\verify-state"
$ArtifactsDir = Join-Path $RepoRoot "target\verify-artifacts\$RunId"
$StateFile = Join-Path $StateDir "$RunId.json"
$BackupDir = Join-Path $StateDir "$RunId-backup"
$DataDir = Join-Path $env:APPDATA "rovic\inki\data"

function Get-RunningInki {
    Get-Process -Name "inki" -ErrorAction SilentlyContinue
}

function Invoke-Doctor {
    $orcaCmd = Get-Command orca -ErrorAction SilentlyContinue
    if (-not $orcaCmd) {
        Write-Error "orca CLI not found on PATH."
        exit 1
    }

    $running = @(Get-RunningInki)

    if (Test-Path $StateFile) {
        $state = Get-Content $StateFile -Raw | ConvertFrom-Json
        $verifyPid = [int]$state.pid
        $proc = $running | Where-Object { $_.Id -eq $verifyPid }
        if (-not $proc) {
            Write-Error "Verification process PID $verifyPid (RunId=$RunId) is not running."
            exit 1
        }
        $others = @($running | Where-Object { $_.Id -ne $verifyPid })
        if ($others.Count -gt 0) {
            Write-Error "Unexpected extra inki process(es) detected: $($others.Id -join ', '). Refusing to drive."
            exit 1
        }
        $windows = & orca computer list-windows --app "pid:$verifyPid" 2>&1
        if ($LASTEXITCODE -ne 0) {
            Write-Error "orca computer list-windows failed for PID $verifyPid`: $windows"
            exit 1
        }
        Write-Output "DOCTOR OK (active run): RunId=$RunId PID=$verifyPid Binary=$BinaryPath DataDir=$DataDir"
        Write-Output $windows
        exit 0
    }

    if ($running.Count -gt 0) {
        $pids = ($running | ForEach-Object { $_.Id }) -join ", "
        Write-Error "Pre-existing inki.exe process(es) running (PID: $pids). Inki shares %APPDATA%\rovic\inki\data; refusing to launch or double-drive a live user session."
        exit 1
    }

    $binExists = Test-Path $BinaryPath
    Write-Output "DOCTOR OK (ready to launch): No inki.exe running. orca=$($orcaCmd.Source) BinaryExists=$binExists ($BinaryPath)"
    exit 0
}

function Invoke-Launch {
    $running = @(Get-RunningInki)
    if ($running.Count -gt 0) {
        $pids = ($running | ForEach-Object { $_.Id }) -join ", "
        Write-Error "Cannot launch: pre-existing inki.exe running (PID: $pids). Refusing to share %APPDATA%\rovic\inki\data."
        exit 1
    }

    if (-not $SkipBuild) {
        Write-Output "Building inki to target/verify..."
        Push-Location $RepoRoot
        try {
            & cargo build --target-dir target/verify
            if ($LASTEXITCODE -ne 0) {
                Write-Error "cargo build --target-dir target/verify failed with exit code $LASTEXITCODE"
                exit 1
            }
        } finally {
            Pop-Location
        }
    }

    if (-not (Test-Path $BinaryPath)) {
        Write-Error "Verification binary not found at $BinaryPath"
        exit 1
    }

    New-Item -ItemType Directory -Force -Path $StateDir | Out-Null
    New-Item -ItemType Directory -Force -Path $ArtifactsDir | Out-Null

    if (Test-Path $BackupDir) {
        Remove-Item -Recurse -Force $BackupDir
    }

    $hadExistingData = Test-Path $DataDir
    if ($hadExistingData) {
        Copy-Item -Recurse -Force $DataDir $BackupDir
        Remove-Item -Recurse -Force $DataDir
    }

    if ($SeedDir -and (Test-Path $SeedDir)) {
        New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
        Copy-Item -Recurse -Force (Join-Path $SeedDir "*") $DataDir
    }

    $proc = Start-Process -FilePath $BinaryPath -PassThru

    $state = @{
        runId           = $RunId
        pid             = $proc.Id
        binary          = $BinaryPath
        dataDir         = $DataDir
        hadExistingData = $hadExistingData
        startedAt       = (Get-Date).ToString("o")
    }
    $state | ConvertTo-Json | Set-Content -Path $StateFile -Encoding UTF8

    $deadline = (Get-Date).AddSeconds(20)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if (-not $p) {
            Write-Error "inki.exe (PID $($proc.Id)) exited unexpectedly during startup (ExitCode=$($proc.ExitCode))."
            exit 1
        }
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        $winOut = & orca computer list-windows --app "pid:$($proc.Id)" 2>&1
        $winExit = $LASTEXITCODE
        $ErrorActionPreference = $prevEap
        if ($winExit -eq 0 -and ($winOut -match "Inki")) {
            $ready = $true
            break
        }
        Start-Sleep -Milliseconds 300
    }

    if (-not $ready) {
        Write-Error "Timed out waiting for Inki main window (PID $($proc.Id))."
        exit 1
    }

    Write-Output "LAUNCHED: RunId=$RunId PID=$($proc.Id) ArtifactsDir=$ArtifactsDir"
}

function Invoke-Cleanup {
    if (-not (Test-Path $StateFile)) {
        Write-Warning "No state file found at $StateFile. Nothing to tear down."
        exit 0
    }

    $state = Get-Content $StateFile -Raw | ConvertFrom-Json
    $verifyPid = [int]$state.pid

    $proc = Get-Process -Id $verifyPid -ErrorAction SilentlyContinue
    if ($proc) {
        Stop-Process -Id $verifyPid -Force -ErrorAction SilentlyContinue
        $proc.WaitForExit(5000) | Out-Null
    }

    if (Test-Path $DataDir) {
        Remove-Item -Recurse -Force $DataDir
    }

    if ($state.hadExistingData -and (Test-Path $BackupDir)) {
        New-Item -ItemType Directory -Force -Path (Split-Path $DataDir -Parent) | Out-Null
        Copy-Item -Recurse -Force $BackupDir $DataDir
    }

    if (Test-Path $BackupDir) {
        Remove-Item -Recurse -Force $BackupDir
    }
    Remove-Item -Force $StateFile -ErrorAction SilentlyContinue

    Write-Output "CLEANUP OK: Stopped PID=$verifyPid, restored data dir, preserved artifacts at $ArtifactsDir"
}

switch ($Action) {
    "doctor"  { Invoke-Doctor }
    "launch"  { Invoke-Launch }
    "cleanup" { Invoke-Cleanup }
}
