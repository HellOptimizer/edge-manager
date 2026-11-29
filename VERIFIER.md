# Vérifier que EdgeManager-3.0.0.exe correspond à ces sources

L'exécutable publié sur https://helloptimizer.fr/software/edge-manager est compilé par `build.ps1` avec le
compilateur C# fourni par Windows (.NET Framework 4.8). Aucun outil à installer.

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
