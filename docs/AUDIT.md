# Audit avant l'arrivée de Mochi Brain

État du code après la 0.3.0 et la page Apprentissage, avant toute modification pour Mochi Brain. Ce document décrit l'existant ; le contrat d'intégration est dans [MOCHI-BRAIN.md](MOCHI-BRAIN.md).

## Ce qui existe

| Sujet | Où | Constat |
| --- | --- | --- |
| Fournisseurs | `providers/mod.rs` | Un trait `Provider` : `stream` et `list_models`. `build` choisit l'implémentation d'après `config/providers.json`. Messages neutres (`Block`), traduits par chaque fournisseur. |
| Ollama | `providers/ollama.rs` | `/api/chat` en lignes JSON, `num_ctx` fixé par les réglages, outils et images. MOCHI ne charge ni ne décharge de modèle : Ollama le fait seul. |
| Choix du modèle | `Settings::provider`, `Settings::models`, `ModelPicker.tsx` | Un modèle par fournisseur. Une fiche d'agent peut imposer son fournisseur et son modèle. |
| Boucle | `agent/mod.rs` | `drive` puis `ask` : compactage, reprises sur erreur passagère, arrêt à tout moment. Commune à la conversation et aux agents. |
| Manager et équipe | `team/mission.rs` | Le Manager découpe et conclut par outils (`create_tasks`, `update_task`, `finish_mission`). Le moteur Rust gère dépendances, limites et messages. Un agent dont le fournisseur n'est pas prêt est absent de la mission, avec la raison. |
| Conversations | `memory/mod.rs` | SQLite, historique en ajout seul, repères de compactage. |
| Diffusion | `providers/sse.rs`, `events.rs` | `Delta` vers le canal interne de Tauri. Aucun port ouvert. |
| Mémoire | `memory/`, `team/store.rs`, `learn/` | Souvenirs, corrections, leçons et consignes validées, mémoire d'équipe, missions passées, documents. Jointes à la demande sous forme de texte : tout fournisseur en profite. |
| Réglages | `config.rs` | JSON en base, validés à l'enregistrement. Clés à part, dans le coffre de Windows. |
| Erreurs | `ProviderError` | Erreurs typées ; `is_transient` décide des reprises, `refuses_images` et `ContextTooLong` déclenchent un nouvel essai adapté. |

## Ce qui manquait pour un modèle installé avec MOCHI

1. Aucune notion de modèle présent sur le disque : version, emplacement, fichiers manquants.
2. Aucun cycle de vie : chargé, déchargé, en échec.
3. `build` crée un fournisseur à chaque requête. Un modèle chargé doit vivre plus longtemps.
4. La taille de contexte vient des réglages. Pour un modèle local, elle vient du modèle.

## Choix retenus

- `MochiBrainProvider` implémente le trait existant. Les agents, leurs consignes, leurs outils et les accords ne changent pas.
- Le modèle chargé appartient à `mochi_brain::Brain`, partagé par tous les agents.
- Le moteur d'inférence est derrière deux traits, `Backend` et `Engine`. Aucun n'est fourni : l'interface réelle du modèle n'est pas encore connue.
- Pas de seconde mémoire : le trait `BrainMemory` donne accès à celle qui existe.
