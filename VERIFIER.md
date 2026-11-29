# Vérifier que EdgeManager-3.0.0.exe correspond à ces sources

L'exécutable publié sur https://helloptimizer.fr/software/edge-manager est compilé par `build.ps1` avec le
compilateur C# fourni par Windows (.NET Framework 4.8). Aucun outil à installer.
Le même fichier est joint à la [Release v3.0.0](https://github.com/HellOptimizer/edge-manager/releases/tag/v3.0.0).

## Quelles sources utiliser

L'exe publié correspond à l'étiquette `v3.0.0` de ce dépôt :

```
git clone -c core.autocrlf=false https://github.com/HellOptimizer/edge-manager.git
cd edge-manager
git checkout v3.0.0
```

L'option `-c core.autocrlf=false` est nécessaire : par défaut, Git pour Windows convertit les fins de ligne
à l'extraction, et l'exe recompilé ne serait plus identique à l'exe publié.

L'archive « Source code » de la Release et l'archive des sources proposée sur https://helloptimizer.fr/code-source
contiennent les mêmes sources.

La branche `main` contient le même code remis en forme (indentation, espaces, retours à la ligne),
sans changement de comportement. Comme la vérification compare l'exe recompilé octet par octet, elle ne réussit
que sur l'étiquette `v3.0.0`. `git diff v3.0.0 main` montre les différences.

## Lancer la vérification

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
python tools/verify_release.py EdgeManager-3.0.0.exe dist/EdgeManager.exe
```

Ce compilateur change trois champs à chaque compilation : l'horodatage de l'en-tête PE, l'identifiant du module (MVID)
et ce même identifiant écrit dans le nom d'une classe générée. Le script remet ces trois champs à zéro dans les deux
fichiers, puis compare **tout le reste octet par octet**.

Résultat attendu : `après neutralisation de l'horodatage et du MVID : IDENTIQUES` (47 octets diffèrent avant).

Le script de vérification demande Python 3 (aucun module supplémentaire).

SHA-256 de l'exe publié : `7514391a7439dca9772ebf7c4e1f3c828c06acb5f65dd7e9f9e2091079d3879d`
