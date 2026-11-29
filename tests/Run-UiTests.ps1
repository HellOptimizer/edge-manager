<#
    Compile et exécute le banc de test de l'interface (rendu hors écran, aucune fenêtre visible).
    Utilisation : powershell -ExecutionPolicy Bypass -File tests\Run-UiTests.ps1 [-OutDir <dossier>]
#>
param([string]$OutDir = (Join-Path $env:TEMP 'EdgeManager-UiTests'))

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$wpf = Join-Path $fw 'WPF'
$exe = Join-Path $root 'dist\EdgeManager.exe'
$work = Join-Path $OutDir 'bin'
New-Item -ItemType Directory -Path $work -Force | Out-Null
Copy-Item $exe $work -Force
$sma = Get-ChildItem (Join-Path $env:WINDIR 'Microsoft.NET\assembly\GAC_MSIL\System.Management.Automation') -Recurse -Filter 'System.Management.Automation.dll' | Select-Object -First 1 -ExpandProperty FullName

& (Join-Path $fw 'csc.exe') /nologo /target:exe /platform:anycpu /nowarn:1607 /utf8output "/out:$(Join-Path $work 'UiHarness.exe')" `
    "/r:$(Join-Path $work 'EdgeManager.exe')" "/r:$(Join-Path $wpf 'PresentationFramework.dll')" "/r:$(Join-Path $wpf 'PresentationCore.dll')" `
    "/r:$(Join-Path $wpf 'WindowsBase.dll')" "/r:$(Join-Path $fw 'System.Xaml.dll')" "/r:$sma" (Join-Path $PSScriptRoot 'UiHarness.cs')
if ($LASTEXITCODE -ne 0) { throw 'Compilation du banc de test impossible.' }

& (Join-Path $work 'UiHarness.exe') $OutDir
exit $LASTEXITCODE
