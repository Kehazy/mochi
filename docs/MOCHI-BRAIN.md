# Mochi Brain : le modèle local

**État : MOCHI pour Windows contient le moteur llama.cpp. Le modèle est à part.** L'entraînement n'existe pas, et rien n'est simulé.

Pour l'utilisateur, Mochi Brain est un modèle comme un autre, sans clé : il se choisit dans la liste sous le message, qui permet aussi d'ajouter un dossier. MOCHI le charge dès qu'il est choisi, et à l'ouverture s'il l'est déjà. Choisir un autre fournisseur le décharge. Les dossiers se retirent dans Paramètres, Modèles IA.

Ce document s'adresse à qui prépare un modèle. L'état de l'application avant ce travail est décrit dans [AUDIT.md](AUDIT.md).

## Vue d'ensemble

```
Conversation et 7 agents ── trait Provider ── MochiBrainProvider ── Brain ── Backend / Engine ── llama-server ── modèle .gguf
                                                                      │
                                                                      └── BrainMemory ── mémoire existante (SQLite)
```

`mochi_brain/llama.rs` est le seul moteur. Un autre s'ajoute à côté, sans toucher aux agents.

## Ce qu'il faut livrer

Un dossier, avec un fichier `mochi-brain.json` à sa racine :

```json
{
  "format_version": 1,
  "name": "Mochi Brain",
  "version": "1.0",
  "runtime": "llama.cpp",
  "context_length": 16384,
  "tools": true,
  "images": false,
  "license": "licence du modèle, et de celui dont il dérive",
  "min_app_version": "0.4.0",
  "files": [
    { "path": "modele.gguf", "size": 4123456789, "sha256": "…" }
  ],
  "options": { "cache_type": "q8_0", "cache_ram": 2048 }
}
```

| Champ | Règle |
| --- | --- |
| `name`, `version` | 1 à 60 lettres, chiffres, espaces, `.`, `_`, `-`. Ensemble, ils forment l'identifiant du modèle : `Mochi Brain-1.0`. |
| `runtime` | Doit correspondre à `Backend::runtime`. |
| `context_length` | Jetons réellement réservés, réponse comprise : pas le maximum annoncé par le modèle, mais ce qui tient en mémoire. 8 192 au moins, car la consigne et les outils de MOCHI en occupent déjà 4 000. |
| `tools` | `true` seulement si le modèle appelle réellement des outils. Sinon, il peut discuter, mais ni agir ni participer aux missions. |
| `files` | Tous les fichiers nécessaires, avec leur taille et leur empreinte SHA-256. Chemins relatifs, sans `..`. |
| `license` | Modèle d'origine et licence. Affiché à l'utilisateur. |
| `options` | Pour llama.cpp : `model` (s'il y a plusieurs .gguf), `cache_type` (`f16`, `q8_0`, `q4_0`), `cache_ram` en Mo, `temperature`, `top_p`, `top_k`. Tout autre réglage est refusé. |

Refusés : programmes et bibliothèques (`.exe`, `.dll`…), scripts, et formats Python qui exécutent du code à l'ouverture (`.pt`, `.pth`, `.pkl`, `.ckpt`). Préférer `.gguf` ou `.safetensors`. Un moteur sous forme de programme séparé ne va pas dans ce dossier : il faut en décider ensemble, car il devra être livré et signé avec MOCHI.

## Le moteur llama.cpp

MOCHI lance `llama-server`, sans fenêtre, et l'arrête avec lui. Il n'écoute que sur 127.0.0.1, sur un port choisi à chaque fois, avec une clé aléatoire que seul MOCHI connaît, sans son interface web ni accès au réseau.

- **Origine** : version officielle, empreinte vérifiée par `scripts/llama.mjs`. Le programme n'est pas dans le dépôt ; `npm run release` le prépare.
- **Démarrage** : MOCHI fait lire d'avance sa consigne et ses outils, pour que la première réponse n'attende pas.
- **Raisonnement** : coupé, sauf si l'effort de réflexion est réglé sur « Élevé ».
- **Développement** : `MOCHI_LLAMA_DIR` donne le dossier du moteur à une version de test.
- **macOS et Linux** : le moteur n'est pas encore livré avec ces versions.

Essai avec un vrai modèle : `MOCHI_LLAMA_DIR=… MOCHI_BRAIN_MODEL=… cargo test --test mochi_brain -- --ignored --nocapture`.

## Écrire un autre moteur

Un type implémente `Backend` (charger), un autre `Engine` (répondre, libérer), puis `Brain::register` l'inscrit au démarrage, dans `lib.rs`.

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
- **Cycle de vie** : chargement automatique à la première demande (`Brain::wake`), un seul modèle chargé à la fois, pas de déchargement pendant une réponse, une panique du moteur au chargement devient une erreur affichée.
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

Rien n'est prévu, ni dans le moteur, ni dans l'interface. Règles à respecter le jour venu :

- partir de `BrainMemory::validated` et de données choisies par l'utilisateur, jamais des conversations sans son accord ;
- écrire le résultat dans un **nouveau dossier**, avec un nouveau numéro de version, sans toucher au modèle utilisé ;
- n'afficher que des mesures réelles.

## Mesures

Qwen3-4B en Q4_K_M sur une RX 6500 XT de 4 Go, contexte de 16 384 : lecture à 80 jetons par seconde, écriture à 9. Consignes lues en 50 secondes environ, puis 3 à 8 secondes par réponse courte. Sur 11 demandes en français avec tous les outils, 10 bons choix, avec un contexte de 8 192. C'est un petit essai, pas une évaluation.
