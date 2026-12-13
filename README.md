# Edge Manager

Edge Manager désactive Microsoft Edge sous Windows 10 et 11, et sait le remettre exactement comme avant. Il ne casse pas WebView2, dont Teams, Outlook ou les Widgets ont besoin (le profil Strict suspend toutefois ses mises à jour, voir plus bas).

![Edge Manager 3.1.0, le tableau de bord](docs/tableau-de-bord.webp)

*Sur mon PC : Edge est bloqué, et les liens qui lui étaient destinés s’ouvrent dans Brave.*

## Télécharger

Prenez l’exe de la [dernière Release](https://github.com/HellOptimizer/edge-manager/releases/latest) ou celui de la [page du site](https://helloptimizer.fr/download/edge-manager), c’est le même fichier. Il n’y a rien à installer : .NET Framework 4.8, dont il a besoin, fait déjà partie de Windows.

L’exe n’est pas signé, donc SmartScreen affiche « Éditeur inconnu » au premier lancement. Si vous voulez vérifier avant de le lancer, [VERIFIER.md](VERIFIER.md) explique comment le comparer aux sources de ce dépôt.

## Utilisation

Double-cliquez sur `EdgeManager.exe`, acceptez l’invite d’administrateur, choisissez le profil puis cliquez sur **Désactiver Edge**. **Restaurer Edge** annule tout.

Après une mise à jour de Windows ou d’Edge, il arrive qu’une protection saute. Le tableau de bord le signale alors et propose **Réappliquer**.

La page **À propos** donne la version et propose **Rechercher une mise à jour**. Rien ne part tant que vous ne cliquez pas : c’est une requête à l’API publique de GitHub, et aucune information sur votre PC n’est envoyée.

Vous pouvez aussi vous passer de l’interface : `powershell -ExecutionPolicy Bypass -File edge.ps1` ouvre un menu dans la console.

## Les deux profils

Le profil Recommandé applique les trois premiers modules, et WebView2 continue de se mettre à jour. Strict ajoute les trois autres, chacun avec sa contrepartie.

| Module | Recommandé | Strict | Ce qu’il fait |
|---|:-:|:-:|---|
| Stratégies de groupe | ✔ | ✔ | Bloque l’installation et les mises à jour d’Edge (tous canaux), le démarrage anticipé, l’arrière-plan et la télémétrie. WebView2 reste à jour. |
| Blocage de l’exécution | ✔ | ✔ | Empêche msedge.exe de démarrer (IFEO). Avec la redirection, les liens de Windows s’ouvrent dans votre navigateur par défaut. |
| Raccourcis | ✔ | ✔ | Retire les raccourcis Edge du Bureau et du menu Démarrer, en les gardant de côté. |
| Tâches planifiées | | ✔ | Désactive les tâches Edge Update. Les mises à jour de WebView2 sont suspendues aussi. |
| Services | | ✔ | Désactive edgeupdate, edgeupdatem et le service Elevation. Même effet sur les mises à jour de WebView2. |
| Blocage réseau | | ✔ | Bloque les serveurs d’Edge dans le fichier hosts. Defender peut le signaler. |

## En ligne de commande

Pratique pour déployer sur plusieurs postes :

```bat
EdgeManager.exe /disable /silent
EdgeManager.exe /disable /strict /search:google /silent
EdgeManager.exe /disable /modules:Policies,Block /noredirect
EdgeManager.exe /enable /silent
EdgeManager.exe /status /json /out:C:\inventaire\edge.json
powershell -ExecutionPolicy Bypass -File edge.ps1 -Action Disable -Silent
```

Codes de retour : `0` succès, `1` échec, `2` partiel, `3` droits insuffisants, `4` erreur de syntaxe. Comme l’exe est une application graphique, utilisez `start /wait` dans cmd.exe pour attendre qu’il ait fini.

## Ce qui est gardé, et où

- Chaque valeur modifiée (registre, services, tâches, hosts, raccourcis) est notée avec sa valeur d’origine dans `HKLM\SOFTWARE\EdgeManager`. Seul un administrateur peut modifier cette clé, et la restauration ne touche qu’aux clés d’Edge.
- Le journal est dans `C:\ProgramData\EdgeManager\Logs\EdgeManager.log` : tout le monde peut le lire, seuls les administrateurs peuvent le modifier.
- Le fichier hosts et les raccourcis d’origine sont copiés dans `C:\ProgramData\EdgeManager\Backup`.
- Le redirecteur n’est installé dans `C:\Program Files\Edge Manager` que si la redirection est active, et il est supprimé à la restauration. Pour le déboguer, définissez la variable d’environnement `EDGEMANAGER_TRACE=C:\chemin\trace.log`.
- Si vous aviez utilisé l’ancien script (v2), ses réglages erronés sont détectés et nettoyés : bouton *Réparer*, `/repair` ou `-Action Repair`.

Les réglages propres à un compte (raccourcis du Bureau personnel, navigateur par défaut, nettoyage des données d’Edge) s’appliquent au compte qui lance Edge Manager en administrateur.

## Compiler et tester

Pas besoin de Visual Studio : `build.ps1` utilise le compilateur fourni avec Windows.

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1               # icône + EdgeManager.exe
powershell -ExecutionPolicy Bypass -File tests\Test-Engine.ps1    # 44 tests du moteur (sans droits admin)
powershell -ExecutionPolicy Bypass -File tests\Run-UiTests.ps1    # redirecteur + rendu de l'interface
# En administrateur : désactivation, vérifications, restauration, comparaison avant/après
powershell -ExecutionPolicy Bypass -File tests\Test-EndToEnd.ps1
```

## Où est quoi

- `edge.ps1` : le moteur. Il marche seul (menu ou ligne de commande) et il est intégré à l’exe.
- `src/` : l’application en C# et XAML (fenêtre, ligne de commande, redirecteur, recherche de mise à jour).
- `tests/` : les tests du moteur, de l’interface, et le test de bout en bout.
- `assets/`, `tools/New-Icon.ps1` : le logo et l’icône.
- `tools/verify_release.py` : la vérification décrite dans [VERIFIER.md](VERIFIER.md).
- `archive/edge_v2_original.ps1` : l’ancien script, gardé pour référence.

## Un problème, une idée ?

Ouvrez une issue ici, ou écrivez-moi depuis [helloptimizer.fr/contact](https://helloptimizer.fr/contact).

## Licence

MIT, voir [LICENSE](LICENSE). Vous pouvez lire le code, le modifier et le réutiliser, y compris dans un projet commercial, tant que la mention de copyright reste. Le logiciel est fourni tel quel, sans garantie.

## Soutenir

Edge Manager est gratuit, sans publicité, et il ne collecte rien. S’il vous a rendu service, un don sur [Ko-fi](https://ko-fi.com/helloptimizer) (carte bancaire ou soutien mensuel) ou par [PayPal](https://paypal.me/HellOptimizerFR) m’aide à continuer. Avec ou sans don, tout reste gratuit.
