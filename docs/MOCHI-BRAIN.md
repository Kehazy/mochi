# Mochi Brain : intégrer le modèle local

**État : l'accueil est prêt, le modèle n'existe pas encore dans MOCHI.** Aucun moteur d'inférence ni d'entraînement n'est inclus. La page Mochi Brain le dit, et rien n'est simulé.

Ce document s'adresse à qui prépare le modèle. Le format ci-dessous est une **proposition de MOCHI** : il se change dans `mochi_brain/package.rs` si le paquet réel a d'autres besoins. L'état de l'application avant ce travail est décrit dans [AUDIT.md](AUDIT.md).

## Vue d'ensemble

```
Conversation et 7 agents ── trait Provider ── MochiBrainProvider ── Brain ── Backend / Engine ── votre modèle
                                                                      │
                                                                      └── BrainMemory ── mémoire existante (SQLite)
```

Tout ce qui est à gauche de `Backend` est écrit et testé. Il reste à écrire un `Backend`.

## Ce qu'il faut livrer

Un dossier, avec un fichier `mochi-brain.json` à sa racine :

```json
{
  "format_version": 1,
  "name": "Mochi Brain",
  "version": "1.0.0",
  "runtime": "identifiant-du-moteur",
  "context_length": 32768,
  "tools": true,
  "images": false,
  "license": "licence du modèle, et de celui dont il dérive",
  "min_app_version": "0.4.0",
  "files": [
    { "path": "poids/modele.gguf", "size": 4123456789, "sha256": "…" }
  ],
  "options": {}
}
```

| Champ | Règle |
| --- | --- |
| `name`, `version` | 1 à 60 lettres, chiffres, espaces, `.`, `_`, `-`. Ensemble, ils forment l'identifiant du modèle : `Mochi Brain-1.0.0`. |
| `runtime` | Doit correspondre à `Backend::runtime`. |
| `context_length` | Jetons, réponse comprise. 8 192 au moins : la consigne et les outils de MOCHI en occupent déjà plusieurs milliers. 32 768 ou plus conviennent mieux aux missions. |
| `tools` | `true` seulement si le modèle appelle réellement des outils. Sinon, il peut discuter, mais ni agir ni participer aux missions. |
| `files` | Tous les fichiers nécessaires, avec leur taille et leur empreinte SHA-256. Chemins relatifs, sans `..`. |
| `options` | Libre. MOCHI le transmet au moteur sans l'interpréter. |

Refusés : programmes et bibliothèques (`.exe`, `.dll`…), scripts, et formats Python qui exécutent du code à l'ouverture (`.pt`, `.pth`, `.pkl`, `.ckpt`). Préférer `.gguf` ou `.safetensors`. Un moteur sous forme de programme séparé ne va pas dans ce dossier : il faut en décider ensemble, car il devra être livré et signé avec MOCHI.

## Ce qu'il faut écrire dans MOCHI

1. Un type qui implémente `Backend` (charger) et un autre qui implémente `Engine` (répondre, libérer), dans `src-tauri/src/mochi_brain/`.
2. L'ajouter à la liste de `backends()`, dans `mochi_brain/mod.rs`.
3. Retirer le test `aucun_moteur_n_est_simule` et mettre ce document à jour.

```rust
#[async_trait]
impl Backend for MonMoteur {
    fn runtime(&self) -> &'static str { "identifiant-du-moteur" }
    async fn load(&self, package: &Package, memory: Arc<dyn BrainMemory>) -> Result<Arc<dyn Engine>, String> { … }
}
```

`Engine::generate` a le même contrat que `Provider::stream`. `providers/ollama.rs` et `providers/chat_completions.rs` sont de bons modèles, à réutiliser si le moteur parle un de ces protocoles.

- Diffuser le texte avec `Delta::Text`, le raisonnement avec `Delta::Thinking`, puis renvoyer la réponse entière dans `Completion`.
- Renvoyer chaque appel d'outil en `Block::ToolUse`, avec un `id` unique et des arguments JSON, et `StopReason::ToolUse`.
- S'arrêter si le futur est abandonné : c'est ainsi que l'utilisateur arrête une tâche.
- Accepter plusieurs demandes à la fois, quitte à les mettre en file : les agents travaillent en parallèle.
- Erreurs : `Stream` et `Network` sont réessayées, `ContextTooLong` allège la conversation, `Api` s'arrête et s'affiche.
- `Package::file` donne le chemin vérifié d'un fichier. Ne pas construire de chemin soi-même.
- Si le moteur est un programme séparé qui écoute sur ce PC, valider son adresse avec `check_local_url`, qui refuse tout ce qui est joignable depuis le réseau. Le fermer dans `unload` et à la fermeture de MOCHI.

## Ce que MOCHI fait déjà

- **Avant de charger** : dossier local, manifeste, chemins, types de fichiers, tailles, empreintes, version de MOCHI, moteur disponible. Chaque problème s'affiche en clair.
- **Cycle de vie** : un seul modèle chargé à la fois, pas de déchargement pendant une réponse, une panique du moteur au chargement devient une erreur affichée.
- **Agents** : aucun changement. Un agent qui suit le réglage général utilise Mochi Brain dès qu'il est choisi, et sa fiche peut imposer un autre modèle. Consignes, outils et accords restent les mêmes.
- **Versions** : ajouter un dossier ne change pas la version utilisée. Seul l'utilisateur la choisit, et rien n'est effacé du disque.

## Mémoire

Il n'y a qu'une mémoire, celle de MOCHI. Les souvenirs utiles sont déjà joints à chaque demande, comme pour les autres fournisseurs : un moteur n'a rien à faire pour en profiter. Pour aller plus loin, `load` reçoit un `BrainMemory` :

| Méthode | Usage |
| --- | --- |
| `remembered` | Préférences, faits, corrections et consignes |
| `search` | Leçons et passages de documents sur un sujet |
| `experiences` | Missions et tâches passées |
| `validated` | Corrections, leçons et consignes écrites ou acceptées par l'utilisateur |
| `suggest` | Proposer une leçon, qui attend son accord |

Si l'utilisateur coupe la mémoire, ces méthodes ne renvoient plus rien.

## Entraînement

Rien n'est prévu côté moteur : l'interface affiche « Indisponible ». Règles à respecter le jour venu :

- partir de `BrainMemory::validated` et de données choisies par l'utilisateur, jamais des conversations sans son accord ;
- écrire le résultat dans un **nouveau dossier**, avec un nouveau numéro de version, sans toucher au modèle utilisé ;
- n'afficher que des mesures réelles.

## À nous dire avec le modèle

1. Quel moteur, et comment il se lance : bibliothèque Rust, programme séparé, serveur local ?
2. Son interface exacte : requêtes, diffusion, format des appels d'outils, erreurs.
3. Mémoire vive et vidéo nécessaires, avec et sans carte graphique.
4. Licence, et modèle de départ s'il y en a un.
5. Nombre de demandes possibles en même temps.
