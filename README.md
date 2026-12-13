# Edge Manager 3.0

Gestionnaire avancé de Microsoft Edge pour Windows 10 et 11, par Hell Optimizer ([helloptimizer.fr/software/edge-manager](https://helloptimizer.fr/software/edge-manager)).
Désactive Edge de façon fiable et **entièrement réversible**, sans casser WebView2 (Teams, Outlook, Widgets…).

- Page de téléchargement : https://helloptimizer.fr/download/edge-manager
- Version publiée : [Release v3.1.0](https://github.com/HellOptimizer/edge-manager/releases/tag/v3.1.0), exécutable identique à celui du site (voir `VERIFIER.md`)

![Logo](assets/logo-256.png)

## Contenu

| Élément | Rôle |
|---|---|
| `dist/EdgeManager.exe` | Créé par `build.ps1`. Application autonome (interface graphique + ligne de commande). Aucun prérequis : .NET Framework 4.8 est intégré à Windows. |
| `edge.ps1` | Moteur v3 : utilisable seul (menu interactif ou ligne de commande) et intégré à l'exécutable. |
| `build.ps1` | Recompile l'exécutable avec le compilateur fourni par Windows (aucun Visual Studio requis). |
| `src/`, `assets/`, `tools/` | Sources C#/XAML, icône et logo, générateur d'icône. |
| `tests/` | Tests automatiques (moteur, interface, bout en bout). |
| `tools/verify_release.py` | Vérifie que l'exe publié correspond à ces sources (voir `VERIFIER.md`) |
| `archive/edge_v2_original.ps1` | Script d'origine, conservé pour référence. |

## Utilisation

**Interface graphique** : double-cliquez sur `EdgeManager.exe`, acceptez l'invite d'administrateur, choisissez le profil puis cliquez sur **Désactiver Edge**. **Restaurer Edge** annule tout.

Si une protection appliquée n'est plus en place (souvent après une mise à jour de Windows ou d'Edge), le tableau de bord le signale et propose **Réappliquer**. La page **À propos** donne la version et propose **Rechercher une mise à jour** : une requête à l'API publique de GitHub, faite seulement quand vous cliquez, sans rien envoyer sur le poste.

**Script seul** : `powershell -ExecutionPolicy Bypass -File edge.ps1` ouvre un menu.

### Profils et modules

| Module | Recommandé | Strict | Effet |
|---|:-:|:-:|---|
| Stratégies de groupe | ✔ | ✔ | Bloque l'installation et les mises à jour d'Edge (tous canaux), le démarrage anticipé, l'arrière-plan, la télémétrie. WebView2 reste à jour. |
| Blocage de l'exécution | ✔ | ✔ | msedge.exe ne peut plus démarrer (IFEO). Avec la redirection, les liens de Windows s'ouvrent dans le navigateur par défaut. |
| Raccourcis | ✔ | ✔ | Retire et sauvegarde les raccourcis Edge (Bureau, menu Démarrer). |
| Tâches planifiées | | ✔ | Désactive les tâches Edge Update. ⚠ suspend aussi les mises à jour de WebView2. |
| Services | | ✔ | Désactive edgeupdate, edgeupdatem et le service Elevation. ⚠ idem. |
| Blocage réseau | | ✔ | Bloque les serveurs Edge dans le fichier hosts. ⚠ peut être signalé par Defender. |

## Déploiement en entreprise

```bat
EdgeManager.exe /disable /silent
EdgeManager.exe /disable /strict /search:google /silent
EdgeManager.exe /disable /modules:Policies,Block /noredirect
EdgeManager.exe /enable /silent
EdgeManager.exe /status /json /out:C:\inventaire\edge.json
powershell -ExecutionPolicy Bypass -File edge.ps1 -Action Disable -Silent
```

Codes de retour : `0` succès · `1` échec · `2` partiel · `3` droits insuffisants · `4` syntaxe.
L'exécutable étant une application graphique, utilisez `start /wait` dans cmd.exe pour attendre la fin.

## Fonctionnement et sûreté

- **Restauration exacte** : chaque valeur modifiée (registre, services, tâches, hosts, raccourcis) est mémorisée avec sa valeur d'origine dans `HKLM\SOFTWARE\EdgeManager`. Seul un administrateur peut modifier cette clé, et la restauration est limitée aux clés Edge.
- **Journal** : `C:\ProgramData\EdgeManager\Logs\EdgeManager.log` (lisible par tous, modifiable par les administrateurs).
- **Sauvegardes** : `C:\ProgramData\EdgeManager\Backup` (fichier hosts, raccourcis).
- **Redirecteur** : installé dans `C:\Program Files\Edge Manager` uniquement si la redirection est active, supprimé à la restauration.
  Diagnostic : définir la variable d'environnement `EDGEMANAGER_TRACE=C:\chemin\trace.log`.
- **Migration v2** : les réglages erronés de l'ancien script sont détectés et nettoyés (bouton *Réparer*, `/repair` ou `-Action Repair`).

## Compilation et tests

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1               # icône + EdgeManager.exe
powershell -ExecutionPolicy Bypass -File tests\Test-Engine.ps1    # 44 tests du moteur (sans droits admin)
powershell -ExecutionPolicy Bypass -File tests\Run-UiTests.ps1    # redirecteur + rendu de l'interface
# En administrateur : désactivation, vérifications, restauration, comparaison avant/après
powershell -ExecutionPolicy Bypass -File tests\Test-EndToEnd.ps1
```

## À savoir

- L'exécutable n'est pas signé : Windows SmartScreen affichera « Éditeur inconnu ». Pour une diffusion professionnelle, signez-le avec un certificat de signature de code (`signtool sign /fd SHA256 …`).
- Les données par utilisateur (raccourcis du Bureau personnel, navigateur par défaut, nettoyage des données Edge) concernent le compte qui lance l'application en administrateur.

## Licence

Code publié sous **licence MIT** (fichier `LICENSE`) : vous pouvez le lire, le compiler, le modifier et le réutiliser,
y compris dans un projet commercial, à condition de conserver la mention de copyright. Le logiciel est fourni tel quel, sans garantie.

## Soutenir le projet

Le logiciel est gratuit, sans publicité ni collecte de données. S’il vous rend service, vous pouvez soutenir
son développement sur [Ko-fi](https://ko-fi.com/helloptimizer) (carte bancaire ou soutien mensuel)
ou par [PayPal](https://paypal.me/HellOptimizerFR). Tout reste gratuit, avec ou sans don.
