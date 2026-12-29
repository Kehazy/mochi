# Sécurité et limites

## Protections

- **Clés API** : Gestionnaire d'identification Windows. Elles ne sont ni dans la base, ni dans le code, ni renvoyées à l'interface. Les valeurs connues et les formats courants de clés sont masqués avant envoi au modèle et écriture au journal.
- **Fichiers** : les outils restent dans le dossier de travail, liens et jonctions compris. Suppression vers la corbeille.
- **Confirmations** : aperçu exact avant l'action. Un fichier modifié entre l'aperçu et l'accord n'est pas écrasé.
- **Web** : adresses locales et privées refusées, même après redirection ou résolution DNS. Une adresse qui ne vient ni de l'utilisateur ni d'une recherche demande un accord, car elle pourrait transporter des données.
- **Connecteurs** : le secret n'est envoyé qu'à l'adresse déclarée. Changer l'adresse supprime le secret.
- **Serveurs MCP** : seul l'utilisateur en ajoute, dans les réglages. Un outil que le serveur n'annonce pas en lecture seule demande un accord à chaque appel, avec le contenu exact, même en mode automatique. Le secret est donné au serveur, jamais au modèle. Un appel n'est jamais relancé automatiquement.
- **Apprentissage** : une leçon ou une consigne proposée par un bilan ne sert qu'après un accord, car le travail jugé a pu contenir une page piégée. Exception : si le plugin Mémoire est en mode automatique, les leçons sont retenues sans demander ; les consignes attendent toujours. Un bilan envoie au fournisseur la demande, le compte rendu et la liste des actions, secrets masqués.
- **Code de MOCHI** : écrire, déplacer ou lancer une commande dans son code source, son dossier d'installation ou ses données demande un accord à chaque fois, même en mode automatique.
- **Mochi Brain** : MOCHI ne télécharge aucun modèle. Un paquet ne peut contenir ni programme, ni script, ni format qui exécute du code à l'ouverture. Ses chemins restent dans son dossier, sur un disque de ce PC, et chaque fichier est comparé à son empreinte avant le chargement. Ajouter une version ne remplace jamais celle qui sert. L'empreinte détecte un fichier abîmé, pas un auteur malveillant : elle vient du même dossier. Le moteur llama.cpp vient de MOCHI, pas du modèle ; il n'écoute que sur ce PC, avec une clé aléatoire, et s'arrête avec MOCHI.
- **Ordinateur** : seules des adresses http(s) et des applications du menu Démarrer peuvent être ouvertes, sans argument.
- **Contrôle de l'écran** : désactivé par défaut. Chaque application se débloque par un accord, même en mode automatique, et chaque texte tapé en demande un, montré en entier. MOCHI ne voit ni ne pilote sa propre fenêtre, les terminaux et les gestionnaires de mots de passe. Il refuse de taper dans un champ de mot de passe et de taper un numéro de carte. Ctrl+Alt+S arrête tout ; si ce raccourci est pris, le contrôle est refusé.
- **Notifications** : elles affichent l'intitulé de l'action ou le titre de la tâche, secrets masqués. Elles se désactivent dans Paramètres > Général.
- **Mises à jour** : au lancement, MOCHI lit un fichier sur GitHub, qui voit donc l'adresse IP. Rien ne s'installe sans un clic. L'installateur reçu doit être signé avec la clé de MOCHI, pour la version annoncée : un faux fichier ou une ancienne version sont refusés. La recherche se désactive dans Paramètres > Général.
- **Interface** : politique de contenu stricte, aucune image distante, aucun accès direct au système.

| Risque | Exemples | Standard | Automatique |
| --- | --- | --- | --- |
| Sûr | lire, chercher, planifier | sans demande | sans demande |
| Sensible | écrire, exécuter, lire une API, mémoriser, ouvrir un site ou une application | demande | sans demande |
| Critique | supprimer, lire ou déplacer un `.env`, toucher à `.git`, POST, changer de dossier | demande | demande |

« Autoriser pour la tâche » vaut pour les écritures dans le dossier, ou pour une commande identique, jusqu'à la fin de la tâche.

## Équipe d'agents

- Les agents passent par les mêmes contrôles que la conversation simple. « Autoriser pour la tâche » vaut pour un seul agent, jusqu'à la fin de la mission.
- Outils, permissions et limites sont figés au lancement. Aucun outil ne permet à un agent de les modifier, et seul le Manager peut conclure une mission.
- L'arrêt d'urgence interrompt toutes les missions et toutes les conversations, et tue les commandes en cours.

## Limites à connaître

- **Un serveur MCP lancé par une commande a vos droits Windows** et démarre dès qu'une tâche commence. MOCHI croit ce que le serveur annonce : un serveur malveillant peut prétendre qu'un outil ne fait que lire. N'ajouter que des serveurs de confiance.
- **« Autoriser pour la tâche » sur une application couvre tous les clics suivants**, y compris acheter, supprimer ou valider. Pour un navigateur, cela couvre tous les sites ouverts. La consigne interdit d'acheter ou de supprimer sans demande claire, mais ce n'est qu'une consigne : pour une application sensible, choisir « Autoriser » à chaque geste.
- Un champ de mot de passe n'est reconnu que si l'application le signale à Windows. Une capture montre tout ce que la fenêtre affiche, sans masquage.
- Les serveurs MCP qui exigent une connexion OAuth ne sont pas pris en charge : il faut un jeton.
- **Les commandes ne sont pas dans un bac à sable.** Elles tournent dans un groupe de processus limité (256 processus, 8 Go, durée maximale, environnement filtré) et tout est tué à l'arrêt. Mais elles gardent les droits Windows de l'utilisateur : une commande autorisée peut lire et modifier des fichiers hors du dossier de travail et accéder au réseau. Lancer les tests ou la compilation d'un projet exécute aussi le code de ce projet.
- La liste de commandes bloquées évite des accidents. Elle ne résiste pas à une commande conçue pour la contourner : relire avant d'autoriser.
- Un message d'un agent à un autre peut transporter une instruction piégée lue ailleurs. Les outils et confirmations de chaque agent restent la limite.
- Les fichiers modifiés par une commande ne sont pas versionnés.
- Une page ou un fichier peut contenir des instructions piégées. La consigne demande de les ignorer, mais la vraie protection reste la confirmation. Le mode automatique la retire.
- Le contenu lu par l'agent et les images jointes sont envoyés au fournisseur choisi. Les métadonnées des images (lieu, appareil) sont retirées. Avec Ollama, il reste sur la machine.
- La base (`%LOCALAPPDATA%\app.mochi.desktop\mochi.db`) contient les conversations, le journal et le texte des documents étudiés en clair.
- La protection du code de MOCHI ne reconnaît une commande qu'à son dossier ou aux chemins qu'elle nomme. Une commande qui les cache, lancée d'ailleurs en mode automatique, ne serait pas repérée.
