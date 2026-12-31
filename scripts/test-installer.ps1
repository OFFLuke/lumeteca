# Installs, runs, updates and uninstalls Lumeteca. Meant for GitHub Actions: on a PC where
# you already use it, it would overwrite your settings, so it refuses to run elsewhere.
param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Only for GitHub Actions' }

$id = 'io.github.offluke.lumeteca'
$dir = "$env:LOCALAPPDATA\Lumeteca"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Test-That([string]$what, [scriptblock]$check, [int]$seconds = 30) {
    $end = (Get-Date).AddSeconds($seconds)
    do {
        try { if (& $check) { Write-Host "OK      $what"; return } } catch { }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $end)
    throw "FAILED  $what"
}
function Invoke-Silent([string]$exe) {
    $p = Start-Process $exe '/S' -PassThru
    if (-not $p.WaitForExit(180000)) { throw "$exe did not finish" }
    if ($p.ExitCode) { throw "$exe returned error $($p.ExitCode)" }
}
function Get-AutoStart { (Get-ItemProperty $run).$id }

Invoke-Silent $Installer
foreach ($f in 'lumeteca.exe', 'DirectML.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll',
    'THIRD-PARTY-LICENSES.txt', 'models\face_detection_yunet_2023mar.onnx', 'models\face_recognition_sface_2021dec.onnx') {
    Test-That "installed $f" { Test-Path "$dir\$f" } 5
}

# an empty library with iPhone access on, reachable only from this computer
$env:LUMETECA_SOLO_LOCALE = '1'
$token = '0123456789abcdef' * 2
$library = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\library").FullName
New-Item -ItemType Directory -Force "$env:APPDATA\$id" | Out-Null
@{ library = $library; phone = @{ enabled = $true; wifi = $false; token = $token; port = $null } } |
    ConvertTo-Json | Set-Content "$env:APPDATA\$id\settings.json" -Encoding utf8
$app = Start-Process "$dir\lumeteca.exe" -PassThru
Test-That 'library index created' { Test-Path "$library\.lumeteca\index.sqlite" }
function Get-Status([string]$cookie) { curl.exe -s -o NUL -w '%{http_code}' --max-time 5 -H "Cookie: $cookie" http://127.0.0.1:8430/ }
Test-That 'iPhone page refused without the key' { (Get-Status 'lumeteca=wrong') -eq '401' }
Test-That 'iPhone page served with the key' { (Get-Status "lumeteca=$token") -eq '200' }
Test-That 'start with Windows enabled' { (Get-AutoStart) -like '*lumeteca.exe*--server*' }
Test-That 'app stays open' { -not $app.HasExited } 5

Invoke-Silent $Installer
Test-That 'update succeeded' { Test-Path "$dir\lumeteca.exe" } 5
Test-That 'update keeps start with Windows' { Get-AutoStart } 5

Invoke-Silent "$dir\uninstall.exe"
Test-That 'app removed' { -not (Test-Path "$dir\lumeteca.exe") }
Test-That 'start with Windows removed' { -not (Get-AutoStart) }
Test-That 'no process left' { -not (Get-Process lumeteca -ErrorAction SilentlyContinue) }
Test-That 'library left in place' { Test-Path "$library\.lumeteca\index.sqlite" } 5
