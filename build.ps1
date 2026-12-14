<#
    Compile EdgeManager.exe (Rust, cible x86_64-pc-windows-gnu) et le copie dans dist\.

    Prérequis :
      - Rust installé avec rustup, chaîne « stable-x86_64-pc-windows-gnu » (version indiquée dans VERIFIER.md) ;
      - dlltool et as (binutils MinGW-w64) dans le PATH, par exemple ceux du paquet MSYS2
        « mingw-w64-ucrt-x86_64-binutils ». Le paramètre -Binutils ajoute leur dossier au PATH.

    Utilisation :  powershell -ExecutionPolicy Bypass -File build.ps1 [-Binutils C:\msys64\ucrt64\bin]
#>
param([string]$Binutils = '')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root
if ($Binutils) { $env:PATH = "$Binutils;$env:PATH" }
foreach ($tool in 'cargo', 'dlltool', 'as') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool introuvable dans le PATH (voir l'en-tête de build.ps1)." }
}

Write-Host ''
Write-Host '  Edge Manager - compilation' -ForegroundColor Cyan

# Chemins neutres dans l'exe : sans cela, les messages d'erreur internes des dépendances garderaient
# le chemin complet du dossier Cargo (et donc le nom du compte Windows), et l'exe changerait d'un PC à l'autre.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$root=/edge-manager"
) -join [char]0x1f

# Cargo écrit sa progression sur la sortie d'erreur : Windows PowerShell 5.1 ne doit pas la prendre pour un échec
$ErrorActionPreference = 'Continue'
cargo build --release --locked --target x86_64-pc-windows-gnu
$code = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($code -ne 0) { throw "Échec de la compilation (code $code)." }

$dist = Join-Path $root 'dist'
if (-not (Test-Path $dist)) { New-Item -ItemType Directory -Path $dist | Out-Null }
$out = Join-Path $dist 'EdgeManager.exe'
Copy-Item (Join-Path $root 'target\x86_64-pc-windows-gnu\release\EdgeManager.exe') $out -Force

$item = Get-Item $out
$hash = (Get-FileHash $out -Algorithm SHA256).Hash.ToLower()
Write-Host ("  OK : {0}  ({1:N0} Ko, version {2})" -f $out, ($item.Length / 1KB), $item.VersionInfo.ProductVersion) -ForegroundColor Green
Write-Host "  SHA-256 : $hash"
Write-Host ''
