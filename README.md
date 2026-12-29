<p align="center">
  <img src="docs/images/banniere.png" alt="MOCHI : une équipe d'agents IA qui travaille sur votre PC, avec votre accord." width="100%">
</p>

<p align="center">
  <a href="https://github.com/Kehazy/mochi/releases/latest"><img src="https://img.shields.io/github/v/release/Kehazy/mochi?label=version&color=f4b0b2&labelColor=19171a" alt="Dernière version"></a>
  <img src="https://img.shields.io/badge/Windows-11%20x64-8fc7e8?labelColor=19171a" alt="Windows 11 x64">
  <img src="https://img.shields.io/badge/moteur-Rust-f39a84?labelColor=19171a" alt="Moteur en Rust">
  <img src="https://img.shields.io/badge/interface-Tauri%202%20%2B%20React-a9d18e?labelColor=19171a" alt="Interface Tauri 2 et React">
</p>

<p align="center">
  <a href="https://github.com/Kehazy/mochi/releases/latest"><b>Télécharger pour Windows</b></a>
  &nbsp;·&nbsp; <a href="https://mochi-ia.vercel.app">Site</a>
  &nbsp;·&nbsp; <a href="#démarrer">Démarrer</a>
  &nbsp;·&nbsp; <a href="docs/ARCHITECTURE.md">Architecture</a>
  &nbsp;·&nbsp; <a href="docs/SECURITE.md">Sécurité</a>
</p>

<p align="center"><b>Français</b> &nbsp;·&nbsp; <a href="README.en.md">English</a></p>

MOCHI est un agent IA autonome pour Windows. Il planifie, agit avec de vrais outils (fichiers, commandes, web), corrige ses erreurs et rend compte. Pour les travaux plus gros, il confie la mission à une équipe d'agents qui se parlent directement.

![La page Équipe et ses sept agents](docs/images/equipe.png)

## L'équipe

| | Agent | Rôle |
| :-: | --- | --- |
| <img src="docs/images/agents/crown.svg" width="56" alt=""> | **Manager** | Compose l'équipe, répartit le travail et conclut la mission |
| <img src="docs/images/agents/glasses.svg" width="56" alt=""> | **Research** | Recherche et analyse d'informations |
| <img src="docs/images/agents/headset.svg" width="56" alt=""> | **Developer** | Développement logiciel |
| <img src="docs/images/agents/beret.svg" width="56" alt=""> | **Designer** | Interfaces et expérience utilisateur |
| <img src="docs/images/agents/magnifier.svg" width="56" alt=""> | **Tester** | Tests et détection de bugs |
| <img src="docs/images/agents/tie.svg" width="56" alt=""> | **Analyst** | Analyse des résultats et améliorations |
| <img src="docs/images/agents/shield.svg" width="56" alt=""> | **Security** | Vérification des risques de sécurité |

Vous pouvez aussi créer vos propres agents. Chacun peut avoir son fournisseur, son modèle, ses outils et ses permissions.

## Vous gardez la main

![Un agent demande l'accord avant d'écrire un fichier, avec le contenu exact](docs/images/accord.png)

- **Accord avant d'agir.** Par défaut, MOCHI demande avant toute action sensible et montre le détail exact : diff, commande ou requête.
- **Prévenu à temps.** Une notification Windows signale un accord attendu ou une tâche finie quand MOCHI est en arrière-plan.
- **Arrêt immédiat.** Le bouton rouge arrête la tâche et tue ses processus.
- **Clés protégées.** Elles sont rangées dans le Gestionnaire d'identification Windows, jamais dans le code ni dans la base.
- **Tout est noté.** Le journal garde la trace des actions effectuées.

> [!IMPORTANT]
> Les commandes autorisées gardent vos droits Windows : elles ne tournent pas dans un bac à sable. Relisez avant d'accepter. Les détails sont dans [Sécurité et limites](docs/SECURITE.md).

## Suivre une mission

![Les tâches d'une mission et leurs dépendances](docs/images/workflow.png)

Les agents travaillent en même temps quand leurs tâches sont indépendantes. Vous voyez leurs échanges, les dépendances, les fichiers partagés et la consommation de jetons.

<sub>Captures prises pendant le test automatique de l'application, avec des réponses d'IA préparées à l'avance.</sub>

## Installer

Télécharger `MOCHI_0.4.0_x64-setup.exe` depuis la page [Releases](https://github.com/Kehazy/mochi/releases/latest), puis le lancer. L'installation se fait pour l'utilisateur courant, sans droits administrateur.

> [!NOTE]
> L'installateur n'est pas signé : Windows SmartScreen peut afficher un avertissement.

Ensuite, MOCHI signale lui-même les nouvelles versions et les installe quand vous le demandez.

## Démarrer

1. Coller une clé Anthropic, OpenAI, xAI, OpenRouter ou Groq : MOCHI la reconnaît et charge ses modèles. Pour Ollama, sans clé, ouvrir **Paramètres > Modèles IA**.
2. Choisir un dossier de travail sous la zone de saisie.
3. Décrire le résultat voulu. Taper `/` affiche des raccourcis. Une image peut être collée, glissée ou choisie, si le modèle sait les lire.

Pour une mission d'équipe, ouvrir **Équipe** et choisir un dossier commun. Une mission arrêtée ou coupée se relance avec **Reprendre la mission**, sans refaire ce qui est terminé. **Limites** borne les jetons, la durée et le nombre d'agents simultanés : une mission consomme nettement plus qu'une conversation, car chaque agent envoie son propre historique.

**Langues :** français et anglais. MOCHI suit la langue de Windows ; le choix se change dans **Paramètres > Général**.

**Fournisseurs :** Anthropic, OpenAI, xAI, OpenRouter, Groq, et Ollama en local, sans clé, avec un modèle qui prend en charge les outils.

**Mochi Brain :** sous Windows, MOCHI fait tourner un modèle sur votre PC, sans clé ni envoi, grâce à llama.cpp. Le modèle est à part : ouvrez la liste des modèles sous le message, ajoutez son dossier, et il se charge tout seul. Le format est décrit dans [Mochi Brain](docs/MOCHI-BRAIN.md).

**Apprentissage :** MOCHI retient vos corrections, fait le bilan des travaux difficiles et étudie vos documents (PDF, .docx, texte). La page **Apprentissage** montre ce qu'il propose : rien ne s'applique avant votre accord, et il ne touche jamais à son propre code sans vous le demander.

**Contrôle de l'écran :** à activer dans **Paramètres > Plugins**. MOCHI regarde une fenêtre, y clique et y tape à votre place, avec votre accord pour chaque application et pour chaque texte. **Ctrl+Alt+S** arrête tout. Il faut un modèle qui lit les images.

**Serveurs MCP :** dans **Paramètres > Serveurs MCP**, ajouter un programme ou une adresse pour donner de nouveaux outils à MOCHI. En équipe, cocher le serveur dans la fiche de chaque agent qui doit s'en servir. Tout envoi demande un accord.

## Développer

Prérequis : Rust, Node.js 22 ou plus, Visual Studio Build Tools (C++).

```
npm install
npm run tauri dev
```

Vérifications :

```
cd src-tauri && cargo test       # moteur, protocoles, outils
cargo test -- --ignored          # accès web réel
npm test                         # état de l'interface
```

Test de bout en bout, dans la vraie fenêtre et avec un faux fournisseur local :

```
npx tauri build --debug --no-bundle --config tests/e2e/tauri.e2e.json
node tests/e2e/run.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/team.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/keys.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/update.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/learn.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/brain.mjs src-tauri/target/debug/mochi.exe captures
node tests/e2e/screen.mjs src-tauri/target/debug/mochi.exe captures     # prend la souris une minute
node tests/e2e/language.mjs src-tauri/target/debug/mochi.exe captures   # aucun texte français en anglais
```

Ces parcours partent d'une interface en français, donc d'un Windows en français.

Créer l'installateur : `npm run release`. Avec la clé de signature (`~/.tauri/mochi.key`), `latest.json` est créé aussi. Joindre **les deux fichiers** de `release/` à la version sur GitHub : sans `latest.json`, les versions installées ne voient pas la mise à jour.

Le site (`site/`) se construit avec `npm install && npm run build` dans ce dossier.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Sécurité et limites](docs/SECURITE.md)
- [Mochi Brain : intégrer le modèle local](docs/MOCHI-BRAIN.md)
