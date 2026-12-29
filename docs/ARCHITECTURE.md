# Architecture

```
src/                 Interface React : components, pages, hooks, services, styles
src-tauri/src/
  agent/             Boucle : modèle, outils, reprises, arrêt
  brain/             Consigne, contexte, historique, compactage
  planner/           Plan, priorités, avancement
  executor/          Contrôle, confirmation, exécution, journal
  memory/            SQLite
  mcp.rs             Serveurs MCP ajoutés par l'utilisateur (kit officiel `rmcp`)
  tools/             Outils, regroupés en plugins
  providers/         Anthropic, OpenAI, xAI, OpenRouter, Groq, Ollama
  security/          Chemins, secrets, confirmations, processus, réseau, écran
  team/              Équipe : profils, orchestrateur, messages, fichiers communs
  commands.rs        Points d'entrée appelés par l'interface
  events.rs          Évènements temps réel
  update.rs          Mises à jour signées, depuis GitHub
  mochi_brain/       Modèle local : paquet, chargement, frontière d'intégration
  learn/             Bilans, propositions à valider, documents étudiés
database/schema.sql  Schéma SQLite
config/              Fournisseurs et consigne système
tests/               Tests d'intégration et de bout en bout
```

Le moteur ne dépend pas de Tauri : `agent::Agent` reçoit une base, un coffre de secrets et un `EventSink`. Les tests l'utilisent sans fenêtre.

## Déroulement d'une tâche

1. `Agent::start` enregistre le message et lance la tâche.
2. `brain` prépare la requête, `providers` diffuse la réponse.
3. Pour chaque appel d'outil, `executor` valide les arguments, évalue le risque, demande l'accord si nécessaire, exécute, masque les secrets et écrit au journal.
4. Les résultats, échecs compris, repartent vers le modèle, qui adapte son plan.
5. La tâche se termine quand le modèle conclut, à l'arrêt, sur une erreur ou à la limite d'étapes.

Autocorrection : reprise avec attente croissante sur les erreurs passagères, refus de relancer un appel qui a déjà échoué deux fois à l'identique, une relance si le plan reste ouvert à la fin.

Le panneau « Actions vérifiées » vient du journal de l'exécuteur, pas du texte du modèle.

## Équipe d'agents

Chaque agent d'une mission est une tâche Tokio (`team/mission.rs`) avec sa boîte de réception (`mpsc`), son modèle, ses réglages et son historique. Il réutilise la boucle de `agent/`, l'exécuteur et les confirmations de la conversation simple.

| Qui décide | Quoi |
| --- | --- |
| Les modèles | découpage, choix des agents, messages, réattribution, contrôle des résultats, conclusion |
| Le moteur Rust | dépendances, démarrage en parallèle, remise des messages, conflits, boucles, limites, arrêt |

Déroulement :

1. Le Manager reçoit l'objectif et appelle `create_tasks`. Les dépendances circulaires sont refusées.
2. Le moteur démarre toute tâche dont les dépendances sont terminées et dont l'agent est libre. L'agent reçoit la description et les résultats dont elle dépend.
3. Les agents s'écrivent avec `team_send`. Un message arrivé pendant qu'un agent travaille lui est remis à l'étape suivante ; sinon il le réveille.
4. `complete_task` prévient le demandeur, le Manager et débloque la suite. Un agent en panne met sa tâche en échec, et le Manager la relance ou la réattribue (4 tentatives au plus).
5. `finish_mission` n'est accepté que si aucune tâche n'est ouverte.

Reprise (`Team::resume`) : une mission arrêtée, coupée ou en échec garde ses tâches terminées. Celles qui étaient en cours ou à venir passent à `interrupted`, puis redémarrent avec le fil de leur agent. Les accords donnés ne sont pas conservés.

Bilan (`learn::review`) : après une mission, ou une tâche en échec, avec une action ratée ou refusée, ou d'au moins 8 actions, une requête sans outil juge le travail à partir du journal. Elle propose des leçons et une consigne, enregistrées dans `proposals`. Acceptées, elles deviennent des souvenirs : les consignes et corrections accompagnent chaque demande, les leçons seulement celles qui leur ressemblent. Les tables de `database/learning.sql` s'ajoutent sans changer la version de la base.

Garde-fous : 12 messages au plus entre deux agents sans progrès, message identique refusé, 60 tâches par mission, relances limitées quand plus personne n'avance, limites de jetons et de durée. L'attente d'une confirmation ne compte pas dans la durée.

Fichiers communs (`team/files.rs`) : un agent ne peut pas remplacer un fichier qu'il n'a pas lu, ou qu'un collègue a changé depuis. Chaque modification faite avec les outils de fichiers est conservée et peut être restaurée, sauf pour un contenu binaire, secret ou de plus de 1 Mo. Les documents partagés suivent la même règle avec `base_version`.

Mémoires : personnelle (visible par l'agent seul) et partagée. Au début d'une mission, chaque agent reçoit les souvenirs et résultats passés qui ont des mots en commun avec l'objectif, sauf ceux d'un autre dossier de travail. Un nouveau souvenir demande un accord. C'est une recherche par mots, pas une recherche sémantique.

## Fournisseurs

| Fournisseur | Protocole |
| --- | --- |
| Anthropic | Messages, version `2026-10-21` |
| OpenAI | Responses, `store: false` (les modèles récents refusent les outils sur Chat Completions) |
| xAI, OpenRouter, Groq | Chat Completions |
| Ollama | `/api/chat`, pour pouvoir fixer `num_ctx` |
| Mochi Brain | Chat Completions, vers un `llama-server` lancé par MOCHI : voir [MOCHI-BRAIN.md](MOCHI-BRAIN.md) |

Les modèles Claude récents lient leur raisonnement à l'historique exact. L'historique est donc en ajout seul : la consigne est fixe, et la date, le dossier et les souvenirs sont joints au dernier message. Un compactage retire tout le raisonnement antérieur. Pour les modèles Claude qui le permettent, le repli automatique côté serveur (`fallbacks`) est activé : une demande déclinée par un filtre de sécurité peut être reprise par un autre modèle Claude.

## Temps réel

Les évènements passent par le canal interne de Tauri plutôt que par un WebSocket. Un WebSocket local ouvrirait un port accessible aux autres programmes de la machine, sans rien apporter ici.

## Ajouter un outil

Implémenter `Tool` (`spec`, `label`, `assess`, `run`) puis l'inscrire dans `tools::plugins()`. `assess` ne modifie rien : il renvoie le risque et l'aperçu. Tout outil qui modifie un état extérieur doit renvoyer au moins `Risk::Sensitive`.

## Ajouter un fournisseur

Compatible Chat Completions : une entrée dans `config/providers.json` suffit. Sinon, implémenter `Provider` et l'ajouter à `providers::build`.

## Systèmes

Windows est le système d'origine. `os.rs` et des blocs `cfg` portent les différences ; `.github/workflows/systemes.yml` teste et construit les trois.

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Commandes | PowerShell 5.1, Job Object | `sh`, groupe de processus | `sh`, groupe de processus |
| Clés | Gestionnaire d'identification | Trousseau | Secret Service (GNOME Keyring, KWallet) |
| Applications | menu Démarrer | dossiers `Applications` | fichiers `.desktop` |
| Contrôle de l'écran | oui | non proposé | non proposé |
| Clic sur une notification | ouvre la conversation | sans effet | sans effet |
| Mise à jour automatique | oui | oui | AppImage seulement |

Hors de Windows, une commande n'a pas de limite de mémoire ni de nombre de processus, et un descendant qui change de groupe de processus peut survivre à l'arrêt.

## Langues

Le français et l'anglais sont écrits côte à côte, là où le texte est utilisé : `tr!` et `trf!` dans le moteur (`src-tauri/src/i18n.rs`), `tr()` dans l'interface (`src/services/i18n.ts`). Les prompts et les agents de départ ont une version `.en`. Changer de langue recharge l'interface et traduit les agents de départ, sauf les textes que l'utilisateur a modifiés. L'historique garde sa langue d'origine.
