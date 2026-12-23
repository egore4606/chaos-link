# Full check of an installed copy on real Windows: start, website, guest, effect, password, stop, second start.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Root)

$ErrorActionPreference = 'Stop'
$runtime = Join-Path $Root 'runtime'
$guest = Join-Path $PSScriptRoot 'e2e-guest.mjs'
function Assert($Condition, [string]$Message) { if (-not $Condition) { throw "E2E: $Message" }; Write-Host "OK: $Message" }
function Read-Json([string]$Name) { Get-Content -LiteralPath (Join-Path $runtime $Name) -Raw | ConvertFrom-Json }
# Background programs started by the launcher inherit its output file and keep it open.
function Read-Shared([string]$Path) {
    $stream = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
    $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
    try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
}
function Hide-Secrets([string]$Text) { $Text -replace '(?i)(key=|пароль[^:]*: )\S+', '$1***' }
function Start-Room {
    $log = Join-Path $env:RUNNER_TEMP "chaos-e2e-$([guid]::NewGuid().ToString('N')).log"
    # Windows PowerShell 5.1 is what the shortcuts use.
    $process = Start-Process powershell.exe -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError "$log.err" -ArgumentList @(
        '-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $Root 'Start-ChaosLink.ps1')`"", '-SkipConsole')
    if (-not $process.WaitForExit(120000)) { throw 'E2E: launcher did not finish in two minutes' }
    $text = Read-Shared $log
    Write-Host (Hide-Secrets $text)
    $state = Read-Json 'directory.json'
    Assert ($state.Status -eq 'registered') "room is registered on the website ($($state.Status) $($state.Error))"
    Assert ($text.Contains('Ссылка для друзей')) 'launcher prints the invitation in readable Russian'
    return [pscustomobject]@{ Code = $state.Code; Tunnel = (Read-Json 'access.json').PublicUrl; Invitation = "$($state.JoinUrl)&key=$((Read-Json 'access.json').ControllerToken)" }
}
function Join-AsGuest($Room, [string]$Expected = 'accepted') {
    & node $guest $Room.Invitation $Expected $Room.Tunnel (Read-Json 'access.json').RoomCode
    Assert ($LASTEXITCODE -eq 0) "guest check: $Expected"
}
function Stop-Room($Room) {
    $process = Start-Process powershell.exe -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $Root 'Stop-ChaosLink.ps1')`"")
    if (-not $process.WaitForExit(60000)) { throw 'E2E: stop script did not finish' }
    # Ask the website through the app itself: "absent" means the stop script has already removed the room.
    $status = Join-Path $runtime 'directory.json'
    Assert (-not (Test-Path -LiteralPath $status)) 'stop script clears the website status'
    @{ Code = $Room.Code } | ConvertTo-Json | Set-Content -LiteralPath $status -Encoding utf8
    $answer = & (Join-Path $Root 'app\control\ChaosLink.Control.exe') --withdraw --root $Root
    Remove-Item -LiteralPath $status -Force
    Assert ($answer -eq 'absent') "stopped room is gone from the website ($answer)"
    $left = Get-Process -Name 'ChaosLink.*', 'cloudflared' -ErrorAction SilentlyContinue
    Assert (-not $left) 'no Chaos Link processes remain'
}

try {
    $first = Start-Room
    Join-AsGuest $first

    "password`nexit" | & (Join-Path $Root 'app\control\ChaosLink.Control.exe') --root $Root | Out-Null
    $changed = (Read-Json 'access.json').ControllerToken
    Assert (-not $first.Invitation.EndsWith($changed)) 'console sets a new guest password'
    Start-Sleep -Seconds 2
    Join-AsGuest $first 'refused'
    Stop-Room $first

    $second = Start-Room
    Assert ($second.Tunnel -ne $first.Tunnel) 'second start uses the new tunnel instead of the saved one'
    Assert ($second.Code -eq $first.Code) 'room code stays the same'
    Join-AsGuest $second
    Stop-Room $second
} catch {
    Get-ChildItem $runtime -Filter *.log -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "--- $($_.Name)"; Hide-Secrets (((Read-Shared $_.FullName) -split "`n" | Select-Object -Last 25) -join "`n") }
    Get-ChildItem $env:RUNNER_TEMP -Filter 'chaos-e2e-*.err' | ForEach-Object { Read-Shared $_.FullName }
    throw
}
Write-Host 'E2E passed.'
