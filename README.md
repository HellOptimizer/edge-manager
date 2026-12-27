# Edge Manager

Edge Manager désactive Microsoft Edge et sait le remettre exactement comme avant. Il est testé sous Windows 11 26H2 ; Windows 10 est visé, sans essai publié. Il ne casse pas WebView2, dont Teams, Outlook ou les Widgets ont besoin (le profil Strict suspend toutefois ses mises à jour, voir plus bas).

![Edge Manager 4.0.0, le tableau de bord](docs/tableau-de-bord.webp)

*Sur mon PC : Edge est bloqué, et les liens qui lui étaient destinés s’ouvrent dans Brave.*

## Ce qui change avec la version 4.0

Edge Manager est réécrit en Rust. C’est désormais un seul exe autonome : il n’a plus besoin de .NET Framework ni de PowerShell. L’interface est nouvelle : au centre du tableau de bord, un anneau entoure msedge.exe avec un segment par protection, vert quand elle est en place, orange si elle a été défaite depuis.

Le reste ne bouge pas : mêmes protections, même ligne de commande, mêmes codes de retour. La version 4.0 relit ce qu’a fait la 3.x (`HKLM\SOFTWARE\EdgeManager`, `C:\ProgramData\EdgeManager`) et sait donc le restaurer. Seul le menu en console `edge.ps1` disparaît : la ligne de commande de l’exe fait la même chose.

## Télécharger

Prenez l’exe de la [dernière Release](https://github.com/HellOptimizer/edge-manager/releases/latest) ou celui de la [page du site](https://helloptimizer.fr/download/edge-manager), c’est le même fichier. Il n’y a rien à installer.

L’exe n’est pas signé, donc SmartScreen affiche « Éditeur inconnu » au premier lancement. Si vous voulez vérifier avant de le lancer, [VERIFIER.md](VERIFIER.md) explique comment le recompiler depuis ce dépôt et retrouver exactement le même fichier.

## Utilisation

Double-cliquez sur `EdgeManager.exe`, acceptez l’invite d’administrateur, choisissez le profil puis cliquez sur **Désactiver Edge**. **Restaurer Edge** annule tout. Un clic sur une protection de l’anneau ouvre son détail dans la page **Modules**.

Après une mise à jour de Windows ou d’Edge, il arrive qu’une protection saute. Son segment passe alors à l’orange et le tableau de bord propose **Réappliquer**.

Sans droits d’administrateur, Edge Manager s’ouvre en lecture seule : il montre l’état du poste et propose de se relancer en administrateur.

La page **À propos** donne la version et propose **Rechercher une mise à jour**. Rien ne part tant que vous ne cliquez pas : c’est une requête à l’API publique de GitHub, et aucune information sur votre PC n’est envoyée.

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
```

Codes de retour : `0` succès, `1` échec, `2` partiel, `3` droits insuffisants, `4` erreur de syntaxe. Comme l’exe est une application graphique, utilisez `start /wait` dans cmd.exe pour attendre qu’il ait fini. `EdgeManager.exe /help` liste toutes les options.

## Ce qui est gardé, et où

- Chaque valeur modifiée (registre, services, tâches, hosts, raccourcis) est notée avec sa valeur d’origine dans `HKLM\SOFTWARE\EdgeManager`. Seul un administrateur peut modifier cette clé, et la restauration ne touche qu’aux clés d’Edge.
- Le journal est dans `C:\ProgramData\EdgeManager\Logs\EdgeManager.log` : tout le monde peut le lire, seuls les administrateurs peuvent le modifier.
- Le fichier hosts et les raccourcis d’origine sont copiés dans `C:\ProgramData\EdgeManager\Backup`.
- Le redirecteur n’est installé dans `C:\Program Files\Edge Manager` que si la redirection est active, et il est supprimé à la restauration. Pour le déboguer, définissez la variable d’environnement `EDGEMANAGER_TRACE=C:\chemin\trace.log`.
- Si vous aviez utilisé l’ancien script (v2), ses réglages erronés sont détectés et nettoyés : bouton *Réparer* ou `/repair`.

Les réglages propres à un compte (raccourcis du Bureau personnel, navigateur par défaut, nettoyage des données d’Edge) s’appliquent au compte qui lance Edge Manager en administrateur.

## Compiler et tester

Il faut Rust (chaîne `x86_64-pc-windows-gnu`, installée avec rustup) et les binutils MinGW-w64, par exemple ceux de MSYS2 (paquet `mingw-w64-ucrt-x86_64-binutils`) :

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 -Binutils C:\msys64\ucrt64\bin   # dist\EdgeManager.exe
cargo test --target x86_64-pc-windows-gnu
```

Les tests couvrent le redirecteur (recherche Windows, liens, fichiers locaux, schémas refusés), le fichier hosts, la relecture d’un état écrit par la version 3.x et les numéros de version.

## Où est quoi

- `src/main.rs` : le point d’entrée, qui choisit entre l’interface, la ligne de commande et le redirecteur.
- `src/engine.rs` : le moteur (les six modules, l’état du poste, la restauration).
- `src/gui/` : l’interface ; `schematic.rs` dessine l’anneau du tableau de bord.
- `src/cli.rs`, `src/redirect.rs`, `src/hosts.rs`, `src/update.rs` : la ligne de commande, le redirecteur, le fichier hosts et la recherche de mise à jour.
- `build.rs` : l’icône, le manifeste et les informations de version intégrés à l’exe.
- `assets/`, `tools/New-Icon.ps1` : le logo et l’icône.
- `archive/edge_v2_original.ps1` : l’ancien script, gardé pour référence.

La version 3.x (C# et PowerShell) reste consultable sur l’étiquette [`v3.1.0`](https://github.com/HellOptimizer/edge-manager/tree/v3.1.0).

## Un problème, une idée ?

Ouvrez une issue ici, ou écrivez-moi depuis [helloptimizer.fr/contact](https://helloptimizer.fr/contact).

## Licence

MIT, voir [LICENSE](LICENSE). Vous pouvez lire le code, le modifier et le réutiliser, y compris dans un projet commercial, tant que la mention de copyright reste. Le logiciel est fourni tel quel, sans garantie.

## Soutenir

Edge Manager est gratuit, sans publicité, et il ne collecte rien. S’il vous a rendu service, un don sur [Ko-fi](https://ko-fi.com/helloptimizer) (carte bancaire ou soutien mensuel) ou par [PayPal](https://paypal.me/HellOptimizerFR) m’aide à continuer. Avec ou sans don, tout reste gratuit.
