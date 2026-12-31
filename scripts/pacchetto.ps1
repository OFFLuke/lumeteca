# Crea l'installer per Windows: npm run pacchetto
# Serve Visual Studio (o i Build Tools) con gli strumenti C++.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

# 1. L'app: la compilazione lascia DirectML.dll accanto all'eseguibile
npm run tauri build -- --no-bundle
if ($LASTEXITCODE) { throw "Compilazione non riuscita ($LASTEXITCODE)" }

# 2. Le librerie Microsoft da mettere accanto all'app, così funziona anche su un PC appena installato
$redist = 'src-tauri\redist'
New-Item -ItemType Directory -Force $redist | Out-Null
Copy-Item 'src-tauri\target\release\DirectML.dll' $redist -Force

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw 'Librerie Visual C++ non trovate' }
foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
    Copy-Item (Join-Path $crt.FullName $dll) $redist -Force
}

# 3. L'installer
npm run tauri bundle -- --bundles nsis --config src-tauri/tauri.pacchetto.json
if ($LASTEXITCODE) { throw "Creazione dell'installer non riuscita ($LASTEXITCODE)" }
Get-ChildItem 'src-tauri\target\release\bundle\nsis\*.exe'
