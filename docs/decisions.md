# Décisions prises par délégation

Le 27/12/2026, l'utilisateur a demandé d'implémenter toutes les étapes, de fusionner dans `main`, et de prendre les décisions à sa place avec un rapport. Ce fichier est ce rapport. Une décision se change à tout moment : dire son numéro.

## Cadre
- Fusion seulement après contrôle complet, relecture indépendante, essais Unreal si le jeu est touché, et GitHub réussi.
- Aucun seuil n'est assoupli pour faire passer un essai. Une valeur sans source reste « supposé » ou « non calé ».
- **Restent à l'utilisateur** : toute dépense (essai avec un vrai agent IA, achat, signature), tout message envoyé en son nom, par exemple aux auteurs de données de vol, toute mise en ligne pour le public (version du jeu, cartes, extension), et ce qui demande sa main (essai avec sa radio).

## Registre

| N° | Date | Décision | Pourquoi | Si elle est mauvaise |
|---|---|---|---|---|
| 1 | 27/12 | Les dégâts passent avant la météo | relus en premier, et ils réparent les vols d'essai | sans effet, les deux sont réunis |
| 2 | 27/12 | Dégâts « Réaliste » en vol libre, « Désactivé » en course et en leçon | une course se compare à conditions égales | un réglage à changer |
| 3 | 27/12 | Le drone encore pilotable avec une seule pale (36 km/h, de biais) reste une limite écrite | aucune donnée publiée pour la corriger honnêtement | choc de biais trop indulgent |
| 4 | 27/12 | La souris ne choisit une ligne de menu qu'après un vrai mouvement | posée, elle ouvrait « Réglages » à la place du vol | un petit mouvement de plus à la souris |
| 5 | 27/12 | Soleil et nuages facultatifs dans la météo | sinon elle écrase l'ambiance choisie pour la carte | une épreuve les écrit elle-même |
| 6 | 27/12 | Jeu empaqueté avancé avant l'atelier dans le jeu | plus grand inconnu, et les extensions en dépendent | atelier un peu plus tard |
| 7 | 27/12 | Les plans des étapes lointaines s'écrivent juste avant leur code | un plan écrit trop tôt décrit un code qui a changé | aucune |
| 8 | 27/12 | Compléments duel, réseau et poursuite : approuvés après audit indépendant favorable | même règle que les conceptions déjà déléguées | document à corriger avant le code |
| 9 | 27/12 | Atelier : une hélice sans banc publié est acceptée avec l'étiquette « supposé », jamais « calé » | sinon presque aucun drone ne serait composable | performances fausses, mais annoncées comme telles |
| 10 | 27/12 | Serveur MCP de l'atelier gardé, mais fait en dernier | l'écran dans le jeu sert d'abord au joueur | atelier piloté par agent plus tard |
| 11 | 27/12 | Réalisme : si la traînée des hélices change, la physique passe en version majeure et les anciens records ne se comparent plus | aucun joueur n'a encore de record à perdre | quelques vols d'essai à refaire |
| 12 | 27/12 | Les données NeuroBEM, sans licence, servent au plus à une mesure locale ; aucun résultat publié | pas de droit clair | une comparaison de moins |
| 13 | 27/12 | Copies de travail fusionnées retirées, leurs mesures de temps et leurs images gardées | elles occupaient environ 90 Go | recompiler si l'on en recrée une |
| 14 | 27/12 | Contre-la-montre jouable dans toutes les météos, mais seul `calme` compte pour les records | sinon le vent rendrait les temps incomparables | classement par météo à ajouter |
| 15 | 27/12 | Un record note le réglage des dégâts et les aides au pilotage | deux vols aidés autrement ne se comparent pas | listes de records plus nombreuses |
| 16 | 27/12 | Documents seuls : contrôle rapide et GitHub suffisent pour fusionner | aucun code n'est touché | aucune |
