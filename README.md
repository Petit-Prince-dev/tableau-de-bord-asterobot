# Tableau de bord Asterobot

Application non officielle pour **Windows** et **Android ARM64**. Elle affiche l’état du personnage, l’activité en cours, les combats, les ressources et les ventes. Elle propose aussi les commandes du bot, le journal et les messages privés. Le code de l’interface est partagé entre les deux plateformes.

Les sources sont livrées sans serveur ni compte préconfiguré. Il faut disposer de sa propre instance Asterobot et d’un bot déjà configuré dans Asteroboard. Le serveur, le jeu et les scripts de jeu ne font pas partie de cette distribution.

## Démarrage

1. Extraire tout le dossier dans un chemin court, par exemple `C:\dev\tableau`.
2. [Compiler l’application](#compiler) pour Windows, Android ou les deux.
3. [Installer le paquet de suivi](#installer-le-suivi) sur le PC hôte d’Asterobot pour les statistiques détaillées.
4. Au premier lancement, saisir l’adresse HTTPS de son serveur et le **nom du bot tel qu’il apparaît dans Asteroboard**. Utiliser uniquement l’origine, par exemple `https://serveur.example:8443`. Le domaine de cet exemple est fictif. Ne pas ajouter `/api` ou `/mcp`, ni de nom d’utilisateur ou de jeton. Cliquer sur **Appliquer**.
5. Ouvrir la roue dentée pour changer d’hôte ou de bot. Le tableau utilise l’API HTTP d’Asterobot. Les commandes et la liste des paquets restent disponibles sans le module de suivi.

Sur Windows, le serveur local peut aussi être joint par `http://localhost:8080` si Asterobot écoute sur ce port sur le même PC. Sur le téléphone, cette adresse désignerait le téléphone lui-même. Utiliser un accès HTTPS privé avec un certificat reconnu, par exemple via un réseau privé déjà configuré. L’application n’embarque pas de VPN et ne gère pas de page de connexion intermédiaire. Restreindre l’accès au serveur aux appareils autorisés. Les commandes pilotent réellement le bot.

## Compiler

Les commandes suivantes se lancent dans PowerShell à la racine du dossier, là où se trouve `Cargo.toml`. La première compilation télécharge les dépendances Rust référencées dans `Cargo.lock`.

### Base commune sous Windows x64

- Visual Studio Build Tools 2022 avec le développement Desktop en C++, MSVC et le SDK Windows.
- Rust stable via rustup avec la chaîne `x86_64-pc-windows-msvc`. Version testée de Rust et Cargo, 1.100.1.
- Le logo, les icônes Android et les 19 portraits sont dans le dépôt. Aucun téléchargement d’image n’est nécessaire.

### Windows

```powershell
cargo test --locked --release
cargo build --locked --release --bin tableau-de-bord
.\target\release\tableau-de-bord.exe
```

L’exécutable inclut les images et le logo. Le module Windows peut enregistrer les résultats d’un script de scan compatible dans `Documents\Scans HDV`. Aucun script de scan ni historique n’est fourni.

### Android

Le script assemble la bibliothèque Rust, le manifeste, les ressources et le service Java de notification. Utiliser le script complet pour obtenir l’APK.

1. Installer un JDK 21. `JAVA_HOME` doit pointer sur le JDK, ou `javac.exe` doit être dans le PATH.
2. Installer le SDK Android. Dans le SDK Manager, activer les détails des paquets puis installer **Android SDK Platform 35**, **Build-Tools 35.0.1** et **NDK (Side by side) 27.3.13750724**. Ajouter **Platform-Tools** pour l’installation USB.
3. Si nécessaire, définir `ANDROID_HOME` vers le SDK et `ANDROID_NDK_ROOT` vers le dossier du NDK. Le script détecte par défaut le SDK sous `%LOCALAPPDATA%\Android\Sdk`. Les paramètres `-Sdk`, `-Ndk` et `-Java` permettent de remplacer les chemins.
4. Installer la cible Rust et générer l’APK.

```powershell
rustup target add aarch64-linux-android
.\android\construire.ps1
```

Lors du premier lancement, `keytool` demande de choisir un mot de passe pour une nouvelle clé locale, puis `apksigner` demande le mot de passe pour signer. La clé est conservée dans `%LOCALAPPDATA%\TableauBordPublic\signature.p12`. Conserver la clé et son mot de passe à part pour les futures mises à jour. Pour utiliser sa propre clé, indiquer `-Keystore` et `-AliasCle`. En intégration continue uniquement, le script accepte le secret d’environnement `TDB_SIGNATURE` pour la durée de la compilation.

L’APK vérifié est écrit dans `target\distribution\Tableau-de-bord.apk`. Si `CARGO_TARGET_DIR` est défini, il remplace `target`. Pour installer et ouvrir sur un seul appareil USB déjà autorisé, utiliser `.\android\construire.ps1 -Installer`. Sans cette option, aucun téléphone n’est modifié.

Cible matérielle prévue pour Android 8 ou plus récent, ARM64 et Vulkan. Identifiant Android `fr.tableaudebord.publicapp`. La version publique utilise son propre stockage. Une installation signée avec une autre clé ne peut pas mettre à jour le même identifiant.

## Installer le suivi

Dans la bibliothèque d’Asteroboard, importer **le petit ZIP du paquet** et lui donner le nom et la version de la ligne correspondante. Conserver les deux fichiers directement à la racine du ZIP. En cas d’installation manuelle, créer un paquet local, copier `index.js` et reproduire son manifeste `asterobot.json`. Vérifier tout paquet installé portant déjà ce nom avant de le remplacer.

| Archive | Nom local | Version | Rôle |
|---|---|---|---|
| [Bibliothèque](archives/tableau-de-bord-1.0.0.zip) | `tableau-de-bord` | `1.0.0` | Module à importer dans les scripts. Il ne se lance pas seul. |
| [Exemple facultatif](archives/exemple-tableau-1.0.0.zip) | `exemple-tableau` | `1.0.0` | Démonstration du suivi sur un bot de test. Installer la bibliothèque en premier. |

Le paquet consommateur doit déclarer sa dépendance. Pour intégrer le suivi à un script existant, fusionner les champs suivants avec son manifeste en conservant les autres dépendances et permissions.

```json
{
  "dependencies": {
    "tableau-de-bord": { "version": "1.0.0" }
  },
  "permissions": ["gamedata"]
}
```

Dans le script, appeler `suivre` une seule fois au démarrage. Par exemple, pour une récolte dont le script connaît les quantités, utiliser cette structure.

```js
import { suivre, activite, progression, compter, recolte } from "tableau-de-bord";

// Au début de la fonction principale du script
suivre({ script: "Exemple", genre: "recolte", compteurs: ["Objets"], butin: "script" });
activite("Travail en cours");
progression(1, 4, "Étapes");

// Dans la fonction qui traite une récolte confirmée
function enregistrerRecolte(idObjet, quantite) {
  recolte(idObjet, quantite);
  compter("Objets", quantite);
}
```

Le [script de démonstration complet](exemple/index.js) ne déplace pas le personnage, n’envoie aucun message et n’effectue aucune transaction. Son lancement remplace temporairement les statistiques de la clé de suivi du bot choisi. Utiliser le [test hors ligne](#tests-hors-ligne) pour ne rien écrire sur un serveur.

### Données échangées

Le script écrit dans la clé mémoire `tableau-de-bord` de son bot et mémorise la classe dans `tableau-de-bord/classe`. L’interface lit les données environ toutes les trois secondes au premier plan, le journal environ toutes les neuf secondes. Les graphiques regroupent les données par cinq minutes. Un même script relancé avec la même vue dans les trente minutes peut reprendre ses compteurs.

| Fonction | Utilisation |
|---|---|
| `suivre({ script, genre, compteurs, seuilBanque, butin })` | `combat` pour les victoires et défaites, `recolte` pour les ressources, `vente` pour les kamas. Les deux dernières vues utilisent le premier compteur pour le graphique. |
| `activite(titre, detail)` | État courant. Le module détecte également les combats et les chargements de carte. |
| `progression(n, total, libelle)` | Avancement. `progression(null)` masque la barre. |
| `compter(nom, n)` | Incrémente un compteur déclaré dans `suivre`. |
| `recolte(id, n)` | Signale une quantité obtenue avec `butin: "script"`. Le mode automatique compare les inventaires et peut confondre un transfert avec une récolte. |
| `vendu(id, kamas)` | Indique les recettes par objet dans la vue vente. Les compteurs du graphique sont alimentés séparément. |
| `chiffres()` et `remettreAZero()` | Consultent et réinitialisent les compteurs de la bibliothèque. |

**Pause** demande l’arrêt du script. **Décharger** l’arrête puis le retire de la session. **Déconnecter** coupe la connexion. Le planning d’Asterobot reste indépendant. Les messages, le journal et les commandes passent directement par l’API. Sur Android, autoriser les notifications pour la veille. Le service lit les événements récents `whisper` et `staff` disponibles dans les alarmes du serveur. L’installation ne modifie aucune règle d’alarme.

## Tests hors ligne

```powershell
cargo test --locked --release
node --experimental-vm-modules tests/paquet.mjs
```

Le test JavaScript nécessite Node.js avec les modules de `node:vm`. Les deux tests utilisent le même exemple de publication fictive. Ils ne contactent aucun serveur de jeu. Le test Windows qui ferait apparaître une notification est ignoré par défaut. Pour régénérer les deux ZIP après modification des modules, exécuter `python outils/paquets.py` avec Python 3.10 ou plus récent.

## Confidentialité et ressources

La configuration initiale est vide. Avant validation d’une adresse et d’un nom de bot, aucune interrogation d’Asterobot n’est lancée. Les réglages, les messages lus et les conversations sont ensuite conservés localement. Android utilise aussi des préférences privées pour le service de veille. Les notifications peuvent afficher le texte d’un message. N’ajouter au dépôt ni données locales de l’application, ni exports, ni captures, ni clés de signature.

Les 19 portraits de classe dans `classes/` sont les images officielles de DOFUS issues de l’encyclopédie d’Ankama. Les droits sur ces illustrations restent à leurs titulaires. Aucune licence de redistribution de ces images n’est fournie avec le code. Le générateur du logo dans `icone/logo.py` utilise Pillow et reste facultatif. Ce projet est indépendant d’Ankama et d’Asterobot.

