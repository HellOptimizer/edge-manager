# Vérifier que EdgeManager-4.0.0.exe correspond à ces sources

L’exécutable publié sur https://helloptimizer.fr/software/edge-manager et joint à la
[Release v4.0.0](https://github.com/HellOptimizer/edge-manager/releases/tag/v4.0.0) est compilé par `build.ps1`.
La compilation est reproductible : avec les mêmes outils, on obtient exactement le même fichier, octet pour octet,
quel que soit le dossier où se trouvent les sources et le compte Windows utilisé.

## Ce qu’il faut

- Rust **1.100.1**, chaîne `x86_64-pc-windows-gnu` :
  `rustup toolchain install 1.100.1-x86_64-pc-windows-gnu`, puis `rustup default 1.100.1-x86_64-pc-windows-gnu`
  (ou `rustup override set` dans le dossier du dépôt) ;
- les binutils MinGW-w64 **2.47** (`dlltool` et `as`), par exemple ceux de MSYS2, paquet
  `mingw-w64-ucrt-x86_64-binutils` 2.47-5.

Les dépendances sont figées par `Cargo.lock` : `build.ps1` compile avec `--locked`.

## Quelles sources utiliser

L’exe publié correspond à l’étiquette `v4.0.0` de ce dépôt :

```
git clone -c core.autocrlf=false https://github.com/HellOptimizer/edge-manager.git
cd edge-manager
git checkout v4.0.0
```

L’option `-c core.autocrlf=false` est nécessaire : par défaut, Git pour Windows convertit les fins de ligne
à l’extraction, ce qui change certains textes intégrés à l’exe.

L’archive « Source code » de la Release et l’archive des sources proposée sur https://helloptimizer.fr/code-source
contiennent les mêmes sources.

## Lancer la vérification

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 -Binutils C:\msys64\ucrt64\bin
Get-FileHash -Algorithm SHA256 EdgeManager-4.0.0.exe
```

`build.ps1` affiche l’empreinte SHA-256 de `dist\EdgeManager.exe` : elle doit être identique à celle de l’exe publié.

Deux réglages rendent la compilation reproductible : `build.ps1` remplace dans l’exe les chemins de votre dossier
Cargo et du dépôt par des chemins neutres (`/cargo`, `/edge-manager`), et `build.rs` demande à l’éditeur de liens
de ne pas inscrire la date de compilation dans l’en-tête de l’exe.

SHA-256 de l’exe publié : `43764d32e72f49453743323253b4cb75de54dbbbff3e932756d0732973f6911a`

Les versions 3.x, écrites en C#, se vérifient avec le VERIFIER.md de l’étiquette `v3.1.0`.
