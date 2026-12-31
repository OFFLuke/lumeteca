# Installa, avvia, aggiorna e disinstalla Lumeteca. Pensato per GitHub Actions: su un PC
# dove la usi già cancellerebbe le impostazioni, quindi altrove si rifiuta di partire.
param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Da usare solo su GitHub Actions' }

$id = 'io.github.offluke.lumeteca'
$dir = "$env:LOCALAPPDATA\Lumeteca"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Test-That([string]$what, [scriptblock]$check, [int]$seconds = 30) {
    $end = (Get-Date).AddSeconds($seconds)
    do {
        try { if (& $check) { Write-Host "OK      $what"; return } } catch { }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $end)
    throw "ERRORE  $what"
}
function Invoke-Silent([string]$exe) {
    $p = Start-Process $exe '/S' -PassThru
    if (-not $p.WaitForExit(180000)) { throw "$exe non ha finito" }
    if ($p.ExitCode) { throw "$exe ha dato errore $($p.ExitCode)" }
}
function Get-AutoStart { (Get-ItemProperty $run).$id }

Invoke-Silent $Installer
foreach ($f in 'lumeteca.exe', 'DirectML.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll',
    'LICENZE-TERZE-PARTI.txt', 'models\face_detection_yunet_2023mar.onnx', 'models\face_recognition_sface_2021dec.onnx') {
    Test-That "installato $f" { Test-Path "$dir\$f" } 5
}

# una libreria vuota e l'accesso da iPhone acceso, raggiungibile solo da questo computer
$env:LUMETECA_SOLO_LOCALE = '1'
$library = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\libreria").FullName
New-Item -ItemType Directory -Force "$env:APPDATA\$id" | Out-Null
@{ library = $library; phone = @{ enabled = $true; wifi = $false; token = '0123456789abcdef' * 2; port = $null } } |
    ConvertTo-Json | Set-Content "$env:APPDATA\$id\settings.json" -Encoding utf8
$app = Start-Process "$dir\lumeteca.exe" -PassThru
Test-That 'indice della libreria creato' { Test-Path "$library\.lumeteca\index.sqlite" }
Test-That 'pagina per iPhone servita' { (Invoke-WebRequest http://127.0.0.1:8430/ -UseBasicParsing -TimeoutSec 5).StatusCode -eq 200 }
Test-That 'avvio con Windows impostato' { (Get-AutoStart) -like '*lumeteca.exe*--server*' }
Test-That "l'app resta aperta" { -not $app.HasExited } 5

Invoke-Silent $Installer
Test-That 'aggiornamento riuscito' { Test-Path "$dir\lumeteca.exe" } 5
Test-That "l'aggiornamento conserva l'avvio con Windows" { Get-AutoStart } 5

Invoke-Silent "$dir\uninstall.exe"
Test-That 'app rimossa' { -not (Test-Path "$dir\lumeteca.exe") }
Test-That 'avvio con Windows rimosso' { -not (Get-AutoStart) }
Test-That 'nessun processo rimasto' { -not (Get-Process lumeteca -ErrorAction SilentlyContinue) }
Test-That 'la libreria resta al suo posto' { Test-Path "$library\.lumeteca\index.sqlite" } 5
