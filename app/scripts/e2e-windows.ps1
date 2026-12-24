# End-to-end Windows CI check of the Tauri NSIS installer:
# silent install -> start -> website registration -> guest effect -> stop & withdraw ->
# upgrade preserves settings -> uninstall leaves nothing behind.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$InstallerPath
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security

function Assert($Condition, [string]$Message) {
    if (-not $Condition) { throw "E2E FAILED: $Message" }
    Write-Host "OK: $Message"
}

$installDir = Join-Path $env:LOCALAPPDATA 'Chaos Link'
$configDir = Join-Path $env:APPDATA 'ChaosLink'
$dataDir = Join-Path $env:LOCALAPPDATA 'ChaosLink-data'
$startMenuLnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Chaos Link.lnk'
$desktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Chaos Link.lnk'
$exePath = Join-Path $installDir 'ChaosLink.exe'
$uninstallerPath = Join-Path $installDir 'uninstall.exe'
$statusPath = Join-Path $dataDir 'status.json'
$secretsPath = Join-Path $configDir 'secrets.dpapi'
$settingsPath = Join-Path $configDir 'settings.json'
$guestScript = Join-Path $PSScriptRoot 'e2e-guest.mjs'

function Read-JsonShared([string]$Path) {
    $stream = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
    $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
    try { return $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Dispose() }
}

function Unprotect-DpapiSecrets([string]$Path) {
    $rawBytes = [IO.File]::ReadAllBytes($Path)
    $rawAscii = [Text.Encoding]::UTF8.GetString($rawBytes)
    Assert (-not $rawAscii.Contains('directorySecret')) 'secrets.dpapi is not plaintext'
    $entropy = [Text.Encoding]::UTF8.GetBytes('ChaosLink-Secrets-v1')
    $plainBytes = [Security.Cryptography.ProtectedData]::Unprotect(
        $rawBytes,
        $entropy,
        [Security.Cryptography.DataProtectionScope]::CurrentUser
    )
    return ([Text.Encoding]::UTF8.GetString($plainBytes) | ConvertFrom-Json)
}

function Wait-ForRoomOnline([int]$TimeoutSeconds = 90) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path -LiteralPath $statusPath) {
            try {
                $st = Read-JsonShared $statusPath
                if ($st.state -eq 'online' -and $st.roomCode -and $st.tunnelUrl) {
                    return $st
                }
                if ($st.state -eq 'error') {
                    throw "Room entered error state: $($st.errorCode)"
                }
            } catch [IO.IOException] {
                # atomic replace in progress
            }
        }
        Start-Sleep -Milliseconds 500
    }
    throw "Timed out waiting for room to reach online state"
}

function Wait-NoProcesses([int]$TimeoutSeconds = 20) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $left = Get-Process -Name 'ChaosLink', 'cloudflared' -ErrorAction SilentlyContinue
        if (-not $left) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

try {
    # Clean any pre-existing state on the runner.
    Remove-Item -LiteralPath $configDir, $dataDir -Recurse -Force -ErrorAction SilentlyContinue

    # 1. Silent per-user install (no elevation).
    Write-Host '=== Step 1: Silent install ==='
    $installProc = Start-Process -FilePath $InstallerPath -ArgumentList '/S' -Wait -PassThru
    Assert ($installProc.ExitCode -eq 0) "silent install exited with code $($installProc.ExitCode)"

    Assert (Test-Path -LiteralPath $exePath -PathType Leaf) 'ChaosLink.exe installed'
    Assert (Test-Path -LiteralPath (Join-Path $installDir 'resources\cloudflared.exe') -PathType Leaf) 'cloudflared.exe bundled'
    Assert (Test-Path -LiteralPath (Join-Path $installDir 'resources\LICENSE-cloudflared.txt') -PathType Leaf) 'cloudflared license bundled'
    Assert (Test-Path -LiteralPath $uninstallerPath -PathType Leaf) 'uninstall.exe created'
    Assert (Test-Path -LiteralPath $startMenuLnk -PathType Leaf) 'Start Menu entry "Chaos Link" exists'
    Assert (-not (Test-Path -LiteralPath $desktopLnk)) 'No desktop shortcut created by default'

    $startMenuPrograms = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $badShortcuts = Get-ChildItem -Path $startMenuPrograms -Recurse -Filter '*Chaos*' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -ne 'Chaos Link.lnk' }
    Assert (-not $badShortcuts) 'No extra stop/uninstall shortcuts in Start Menu'

    # 2. Configure consent + autoStartRoom and launch installed app.
    Write-Host '=== Step 2: Start app, register room, trigger guest effect ==='
    New-Item -ItemType Directory -Force -Path $configDir, (Join-Path $configDir 'screamer\images'), (Join-Path $configDir 'screamer\sounds') | Out-Null
    $testScreamerFile = Join-Path $configDir 'screamer\images\ci-keep.png'
    [IO.File]::WriteAllBytes($testScreamerFile, [byte[]](0x89, 0x50, 0x4E, 0x47))

    # Minimal valid AppSettings matching schema_version 1 with consent accepted & auto-start enabled.
    $initialSettings = @{
        schemaVersion = 1
        language = 'en'
        consentAccepted = $true
        consentVersion = 1
        startWithWindows = $false
        autoStartRoom = $true
        closeToTray = $true
        trayExplained = $true
        emergencyHotkey = 'Ctrl+Shift+F12'
        checkUpdates = $false
        lastUpdateCheckAt = $null
        directoryUrl = 'https://chaos.egore4606.eu'
        localRoom = 'K7M2'
        screamerImagesDir = (Join-Path $configDir 'screamer\images')
        screamerSoundsDir = (Join-Path $configDir 'screamer\sounds')
        legacyMigrationDone = $true
        effects = @{}
    }
    [IO.File]::WriteAllText($settingsPath, ($initialSettings | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))

    Start-Process -FilePath $exePath -WorkingDirectory $installDir | Out-Null

    $online = Wait-ForRoomOnline -TimeoutSeconds 90
    Assert ($online.state -eq 'online') "room online: code=$($online.roomCode) tunnel=$($online.tunnelUrl)"
    Assert (Get-Process -Name 'cloudflared' -ErrorAction SilentlyContinue) 'cloudflared.exe running under app'

    $secrets = Unprotect-DpapiSecrets $secretsPath
    Assert ($secrets.directorySecret -match '^[a-f0-9]{64}$') 'DPAPI directorySecret valid'
    Assert ($secrets.guestPassword.Length -ge 8) 'DPAPI guestPassword valid'

    $logFile = Join-Path $dataDir 'logs\chaos-link.log'
    Assert (Test-Path -LiteralPath $logFile -PathType Leaf) 'log file created in ChaosLink-data\logs'
    $logText = Get-Content -LiteralPath $logFile -Raw
    Assert (-not $logText.Contains($secrets.directorySecret)) 'logs do not contain directorySecret'
    Assert (-not $logText.Contains($secrets.guestPassword)) 'logs do not contain guestPassword'

    $invitationUrl = "https://chaos.egore4606.eu/join#room=$($online.roomCode)&key=$([Uri]::EscapeDataString($secrets.guestPassword))"
    & node $guestScript $invitationUrl 'accepted' $online.tunnelUrl $online.localRoom
    Assert ($LASTEXITCODE -eq 0) 'guest connected through tunnel and triggered jump effect'

    # 3. Clean stop via --quit & verify website withdrawal.
    Write-Host '=== Step 3: Clean stop and website withdrawal ==='
    $quitProc = Start-Process -FilePath $exePath -ArgumentList '--quit' -Wait -PassThru
    Assert ($quitProc.ExitCode -eq 0) '--quit exited cleanly'
    Assert (Wait-NoProcesses -TimeoutSeconds 20) 'ChaosLink.exe and cloudflared.exe terminated cleanly'

    # Verify room withdrawn from website (respect Cloudflare challenge).
    $checkScript = @"
const res = await fetch('https://chaos.egore4606.eu/api/rooms/$($online.roomCode)', {
  headers: { 'User-Agent': 'ChaosLink-E2E/1.0' }
});
if (res.headers.get('cf-mitigated') === 'challenge') {
  console.log('::warning::SKIPPED: withdrawal check (Cloudflare challenge)');
  process.exit(0);
}
if (res.status !== 404) {
  console.error('Expected 404 after withdrawal, got ' + res.status);
  process.exit(1);
}
console.log('Confirmed room withdrawn from website (HTTP 404)');
"@
    & node -e $checkScript
    Assert ($LASTEXITCODE -eq 0) 'website room withdrawal verified'

    # 4. Upgrade preserves settings, DPAPI secrets, and screamer files.
    Write-Host '=== Step 4: Upgrade preserves settings and screamer files ==='
    $secretsHashBefore = (Get-FileHash -LiteralPath $secretsPath -Algorithm SHA256).Hash
    $upgradeProc = Start-Process -FilePath $InstallerPath -ArgumentList '/S' -Wait -PassThru
    Assert ($upgradeProc.ExitCode -eq 0) 'silent upgrade succeeded'
    $secretsHashAfter = (Get-FileHash -LiteralPath $secretsPath -Algorithm SHA256).Hash
    Assert ($secretsHashBefore -eq $secretsHashAfter) 'upgrade preserved DPAPI secrets'
    Assert (Test-Path -LiteralPath $testScreamerFile -PathType Leaf) 'upgrade preserved user screamer file'
    Assert (-not (Test-Path -LiteralPath $desktopLnk)) 'upgrade did not create unwanted desktop shortcut'

    # 4b. The app updates itself: same switches as `launch_installer` in src-tauri/src/win32/system.rs.
    # The room was open, so the new version must open it again although auto-start is off.
    Write-Host '=== Step 4b: Update from inside the running app ==='
    $initialSettings.autoStartRoom = $false
    [IO.File]::WriteAllText($settingsPath, ($initialSettings | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
    Start-Process -FilePath $exePath -ArgumentList '--resume-room' -WorkingDirectory $installDir | Out-Null
    $beforeUpdate = Wait-ForRoomOnline -TimeoutSeconds 90
    $oldPid = (Get-Process -Name 'ChaosLink').Id
    $updatesDir = Join-Path $dataDir 'updates'
    New-Item -ItemType Directory -Force -Path $updatesDir | Out-Null
    $downloaded = Join-Path $updatesDir 'ChaosLink-Setup.exe'
    Copy-Item -LiteralPath $InstallerPath -Destination $downloaded
    $updateProc = Start-Process -FilePath $downloaded -ArgumentList '/P', '/UPDATE', '/R', '/ARGS', '--resume-room' -WorkingDirectory $updatesDir -PassThru
    Assert ($updateProc.WaitForExit(90000)) 'update installer finished by itself'
    Assert ($updateProc.ExitCode -eq 0) 'update installer succeeded'
    $deadline = (Get-Date).AddSeconds(90)
    do {
        Start-Sleep -Milliseconds 500
        $afterUpdate = Wait-ForRoomOnline -TimeoutSeconds 90
    } while ($afterUpdate.tunnelUrl -eq $beforeUpdate.tunnelUrl -and (Get-Date) -lt $deadline)
    $newProc = @(Get-Process -Name 'ChaosLink')
    Assert ($newProc.Count -eq 1 -and $newProc[0].Id -ne $oldPid) 'the new version runs, the old one is gone'
    Assert ($afterUpdate.roomCode -eq $online.roomCode) 'the open room came back under the same code'
    $deadline = (Get-Date).AddSeconds(20)
    while ((Test-Path -LiteralPath $updatesDir) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
    Assert (-not (Test-Path -LiteralPath $updatesDir)) 'the used installer was removed'
    Start-Process -FilePath $exePath -ArgumentList '--quit' -Wait
    Assert (Wait-NoProcesses -TimeoutSeconds 20) 'the updated app closes cleanly'
    $initialSettings.autoStartRoom = $true
    [IO.File]::WriteAllText($settingsPath, ($initialSettings | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))

    # 5. Uninstall while running closes app cleanly and leaves nothing behind.
    Write-Host '=== Step 5: Uninstall closes running app and leaves nothing behind ==='
    # Add autostart registry entry to verify uninstaller removes it too.
    New-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'ChaosLink' -Value "`"$exePath`"" -PropertyType String -Force | Out-Null

    Start-Process -FilePath $exePath -WorkingDirectory $installDir | Out-Null
    $online2 = Wait-ForRoomOnline -TimeoutSeconds 90
    Assert ($online2.roomCode -eq $online.roomCode) 'room code stayed identical across restart'
    Assert ($online2.tunnelUrl -ne $online.tunnelUrl) 'second start uses a fresh tunnel URL'

    # Run NSIS uninstaller silently; NSIS copies uninstall.exe to %TEMP%\Un*.exe and spawns it
    # with `_?=<installDir>`, so wait until both the initial launcher and its `_?=` child finish.
    $uLauncher = Start-Process -FilePath $uninstallerPath -ArgumentList '/S' -PassThru
    $uLauncher.WaitForExit(30000) | Out-Null

    $uninstallDeadline = (Get-Date).AddSeconds(60)
    $seenChild = $false
    while ((Get-Date) -lt $uninstallDeadline) {
        $child = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
            Where-Object { $_.CommandLine -and $_.CommandLine.Contains("_?=$installDir") }
        if ($child) {
            $seenChild = $true
        } elseif ($seenChild -or -not (Test-Path -LiteralPath $installDir)) {
            Start-Sleep -Milliseconds 500
            $childAgain = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
                Where-Object { $_.CommandLine -and $_.CommandLine.Contains("_?=$installDir") }
            if (-not $childAgain) { break }
        }
        Start-Sleep -Milliseconds 300
    }

    Assert (Wait-NoProcesses -TimeoutSeconds 10) 'no ChaosLink or cloudflared processes left after uninstall'
    Assert (-not (Test-Path -LiteralPath $installDir)) "install directory removed ($installDir)"
    Assert (-not (Test-Path -LiteralPath $startMenuLnk)) 'Start Menu shortcut removed'
    Assert (-not (Test-Path -LiteralPath $desktopLnk)) 'Desktop shortcut absent'
    Assert (-not (Test-Path -LiteralPath $dataDir)) "data/logs/WebView2 directory removed ($dataDir)"
    Assert (-not (Test-Path -LiteralPath $configDir)) "settings/secrets/screamers directory removed ($configDir)"

    $runProps = Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue
    Assert (-not ($runProps -and $runProps.PSObject.Properties['ChaosLink'])) 'autostart registry entry removed'

    $uninstallKeys = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue |
        Where-Object { (Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue).DisplayName -eq 'Chaos Link' }
    Assert (-not $uninstallKeys) 'Uninstall registry entry removed'

    Write-Host 'ALL WINDOWS E2E CHECKS PASSED!'
} catch {
    Write-Host '--- DIAGNOSTIC DUMP ---'
    if (Test-Path -LiteralPath $statusPath) {
        Write-Host "status.json:"
        Get-Content -LiteralPath $statusPath -ErrorAction SilentlyContinue
    }
    Get-ChildItem (Join-Path $dataDir 'logs') -Filter *.log -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "--- $($_.Name) ---"
        Get-Content -LiteralPath $_.FullName -Tail 40 -ErrorAction SilentlyContinue
    }
    Get-Process -Name 'ChaosLink', 'cloudflared' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    throw
}
