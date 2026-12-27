# MOCHI

Agent IA autonome pour Windows. Il planifie, agit avec des outils réels, corrige ses erreurs et rend compte. Moteur en Rust, application Tauri 2, interface React.

## Installer

Télécharger `MOCHI_0.1.1_x64-setup.exe` depuis la page [Releases](https://github.com/Kehazy/mochi/releases/latest), puis le lancer. L'installation se fait pour l'utilisateur courant, sans droits administrateur. L'installateur n'est pas signé : Windows SmartScreen peut afficher un avertissement.

## Démarrer

1. **Paramètres > Modèles IA** : choisir un fournisseur, coller sa clé, tester la connexion, choisir un modèle. Ollama fonctionne sans clé, avec un modèle qui prend en charge les outils.
2. Choisir un dossier de travail sous la zone de saisie.
3. Décrire le résultat voulu. Taper `/` affiche des raccourcis.

MOCHI demande une confirmation avant toute action sensible et montre le détail exact : diff, commande ou requête. Le bouton rouge arrête la tâche et tue ses processus.

## Travailler en équipe

La section **Équipe** confie une mission à plusieurs agents : Manager, Research, Developer, Designer, Tester, Analyst et Security, plus ceux que vous créez. Le Manager répartit le travail, les agents se parlent directement et travaillent en même temps quand leurs tâches sont indépendantes.

- Chaque agent peut avoir son propre fournisseur, son modèle, ses outils et ses permissions. Par défaut, tous utilisent le réglage général.
- Choisir un dossier commun pour que l'équipe puisse lire et écrire des fichiers.
- **Limites** borne les jetons, la durée et le nombre d'agents simultanés. Une mission consomme nettement plus qu'une conversation, car chaque agent envoie son propre historique.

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
```

Créer l'installateur : `npm run tauri build`. Il est placé dans `src-tauri/target/release/bundle/nsis/`.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Sécurité et limites](docs/SECURITE.md)
