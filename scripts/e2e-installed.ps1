# Full check of an installed copy on real Windows: start, website, guest, effect, password, stop, second start.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Root)

$ErrorActionPreference = 'Stop'
$runtime = Join-Path $Root 'runtime'
$guest = Join-Path $PSScriptRoot 'e2e-guest.mjs'
$log = Join-Path $env:RUNNER_TEMP 'chaos-e2e-start.log'
function Assert($Condition, [string]$Message) { if (-not $Condition) { throw "E2E: $Message" }; Write-Host "OK: $Message" }
function Read-Json([string]$Name) { Get-Content -LiteralPath (Join-Path $runtime $Name) -Raw | ConvertFrom-Json }
function Start-Room {
    # Windows PowerShell 5.1 is what the shortcuts use.
    $process = Start-Process powershell.exe -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError "$log.err" -ArgumentList @(
        '-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $Root 'Start-ChaosLink.ps1')`"", '-SkipConsole')
    if (-not $process.WaitForExit(120000)) { throw 'E2E: launcher did not finish in two minutes' }
    $text = [IO.File]::ReadAllText($log, [Text.Encoding]::UTF8)
    Write-Host ($text -replace '(?i)(key=|пароль[^:]*: )\S+', '$1***')
    $state = Read-Json 'directory.json'
    Assert ($state.Status -eq 'registered') "room is registered on the website ($($state.Status) $($state.Error))"
    Assert ($text.Contains('Ссылка для друзей')) 'launcher prints the invitation in readable Russian'
    return [pscustomobject]@{ Code = $state.Code; Tunnel = (Read-Json 'access.json').PublicUrl; Invitation = "$($state.JoinUrl)&key=$((Read-Json 'access.json').ControllerToken)" }
}
function Join-AsGuest([string]$Invitation, [string]$Expected = 'accepted') {
    & node $guest $Invitation $Expected
    Assert ($LASTEXITCODE -eq 0) "guest is $Expected"
}
function Stop-Room([string]$Code, [string]$Site) {
    $process = Start-Process powershell.exe -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $Root 'Stop-ChaosLink.ps1')`"")
    if (-not $process.WaitForExit(60000)) { throw 'E2E: stop script did not finish' }
    $status = (Invoke-WebRequest "$Site/api/rooms/$Code" -SkipHttpErrorCheck).StatusCode
    Assert ($status -eq 404) 'stopping removes the room from the website at once'
    $left = Get-Process -Name 'ChaosLink.*', 'cloudflared' -ErrorAction SilentlyContinue
    Assert (-not $left) 'no Chaos Link processes remain'
}

try {
    $first = Start-Room
    $site = ([Uri]$first.Invitation).GetLeftPart([UriPartial]::Authority)
    Join-AsGuest $first.Invitation

    "password`nexit" | & (Join-Path $Root 'app\control\ChaosLink.Control.exe') --root $Root | Out-Null
    $changed = (Read-Json 'access.json').ControllerToken
    Assert (-not $first.Invitation.EndsWith($changed)) 'console sets a new guest password'
    Start-Sleep -Seconds 2
    Join-AsGuest $first.Invitation 'refused'
    Stop-Room $first.Code $site

    $second = Start-Room
    Assert ($second.Tunnel -ne $first.Tunnel) 'second start uses the new tunnel instead of the saved one'
    Assert ($second.Code -eq $first.Code) 'room code stays the same'
    Join-AsGuest $second.Invitation
    Stop-Room $second.Code $site
} catch {
    Get-ChildItem $runtime -Filter *.log -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "--- $($_.Name)"; Get-Content -LiteralPath $_.FullName -Tail 25 }
    if (Test-Path "$log.err") { Get-Content "$log.err" }
    throw
}
Write-Host 'E2E passed.'
