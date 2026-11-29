<#
    Compile EdgeManager.exe avec le compilateur C# intégré à Windows (.NET Framework 4.8).
    Aucune installation requise (ni Visual Studio, ni SDK).

    Utilisation :  powershell -ExecutionPolicy Bypass -File build.ps1
#>
param([switch]$SkipIcon)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$src = Join-Path $root 'src'
$assets = Join-Path $root 'assets'
$dist = Join-Path $root 'dist'

Write-Host ''
Write-Host '  Edge Manager - compilation' -ForegroundColor Cyan

# 1. Icône
if (-not $SkipIcon -or -not (Test-Path (Join-Path $assets 'EdgeManager.ico'))) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File (Join-Path $root 'tools\New-Icon.ps1') -OutDir $assets
    if ($LASTEXITCODE -ne 0) { throw "Génération de l'icône impossible." }
}

# 2. Vérification du moteur PowerShell embarqué
$tokens = $null; $errors = $null
[void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'edge.ps1'), [ref]$tokens, [ref]$errors)
if ($errors) { $errors | ForEach-Object { Write-Host "  edge.ps1 L$($_.Extent.StartLineNumber) : $($_.Message)" -ForegroundColor Red }; throw 'Erreur de syntaxe dans edge.ps1' }

# 3. Compilation
$fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
if (-not (Test-Path $fw)) { $fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319' }
$csc = Join-Path $fw 'csc.exe'
$wpf = Join-Path $fw 'WPF'
$sma = Get-ChildItem (Join-Path $env:WINDIR 'Microsoft.NET\assembly\GAC_MSIL\System.Management.Automation') -Recurse -Filter 'System.Management.Automation.dll' |
       Select-Object -First 1 -ExpandProperty FullName
if (-not (Test-Path $csc)) { throw "Compilateur introuvable : $csc" }
if (-not $sma) { throw 'System.Management.Automation.dll introuvable (Windows PowerShell 5.1 requis).' }

if (-not (Test-Path $dist)) { New-Item -ItemType Directory -Path $dist | Out-Null }
$out = Join-Path $dist 'EdgeManager.exe'

$cscArgs = @(
    '/nologo', '/target:winexe', '/platform:anycpu', '/optimize+', '/utf8output', '/nowarn:1607',
    "/out:$out",
    "/win32icon:$(Join-Path $assets 'EdgeManager.ico')",
    "/win32manifest:$(Join-Path $src 'app.manifest')",
    "/r:$(Join-Path $wpf 'PresentationFramework.dll')",
    "/r:$(Join-Path $wpf 'PresentationCore.dll')",
    "/r:$(Join-Path $wpf 'WindowsBase.dll')",
    "/r:$(Join-Path $fw 'System.Xaml.dll')",
    "/r:$sma",
    '/r:System.dll', '/r:System.Core.dll', '/r:System.Xml.dll',
    "/resource:$(Join-Path $root 'edge.ps1'),EdgeManager.Engine.ps1",
    "/resource:$(Join-Path $src 'Theme.xaml'),EdgeManager.Theme.xaml",
    "/resource:$(Join-Path $src 'MainWindow.xaml'),EdgeManager.MainWindow.xaml",
    "/resource:$(Join-Path $src 'Dialog.xaml'),EdgeManager.Dialog.xaml",
    "/resource:$(Join-Path $src 'Notice.xaml'),EdgeManager.Notice.xaml",
    "/resource:$(Join-Path $assets 'EdgeManager.ico'),EdgeManager.Icon.ico"
) + @(Get-ChildItem (Join-Path $src '*.cs') | ForEach-Object { $_.FullName })

& $csc @cscArgs
if ($LASTEXITCODE -ne 0) { throw "Échec de la compilation (code $LASTEXITCODE)." }

$item = Get-Item $out
Write-Host ("  OK : {0}  ({1:N0} Ko, version {2})" -f $out, ($item.Length / 1KB), $item.VersionInfo.FileVersion) -ForegroundColor Green
Write-Host ''
