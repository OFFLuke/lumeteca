# Builds the Windows installer: npm run package
# Needs Visual Studio (or the Build Tools) with the C++ tools.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

# 1. The app: the build leaves DirectML.dll next to the executable
npm run tauri build -- --no-bundle
if ($LASTEXITCODE) { throw "Build failed ($LASTEXITCODE)" }

# 2. The Microsoft libraries that go next to the app, so it also runs on a freshly installed PC
$redist = 'src-tauri\redist'
New-Item -ItemType Directory -Force $redist | Out-Null
Copy-Item 'src-tauri\target\release\DirectML.dll' $redist -Force

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw 'Visual C++ libraries not found' }
foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
    Copy-Item (Join-Path $crt.FullName $dll) $redist -Force
}

# 3. The installer
npm run tauri bundle -- --bundles nsis --config src-tauri/tauri.package.json
if ($LASTEXITCODE) { throw "Packaging failed ($LASTEXITCODE)" }
Get-ChildItem 'src-tauri\target\release\bundle\nsis\*.exe'
