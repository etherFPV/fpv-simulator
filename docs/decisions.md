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
| 17 | 27/12 | Duel laser : les chocs restent réalistes ; caméra jusqu'à 20° après un essai jouable | un duel sans risque de choc serait artificiel | duel trop dur pour un débutant |
| 18 | 27/12 | Duel laser : un drone désarmé peut être touché ; le temps s'arrête pendant la protection, 8 minutes au plus | sinon le meneur s'écrase exprès pour rester intouchable | parties un peu plus longues |
| 19 | 27/12 | Réseau : bibliothèque `quinn`, réseau local seulement, invitation à copier-coller, livré « expérimental » | jamais essayé entre deux vrais ordinateurs | à refaire avec une autre bibliothèque |
| 20 | 27/12 | Réseau : pas de code avant l'isolation de Betaflight et une réponse à la faille connue de `quinn-proto` | Betaflight écoute sans protection | réseau plus tardif |
| 21 | 27/12 | Couper le réseau pendant un duel compte comme un abandon | sinon un perdant annule la partie | une vraie panne fait perdre |
| 22 | 27/12 | Poursuite : dégâts réels, 3, 1 ou 0 reprises, repère quand un arbre cache le drone sauf en expert ; premier essai sur le bando | « un choc et c'est perdu » découragerait | difficulté à régler |
| 23 | 27/12 | Terrain école avant les formes en ruine ; plaine lointaine sans collision hors de la zone de vol | les leçons attendent leur carte | ruines plus tard |
| 24 | 27/12 | Jeu installable : version Shipping seule, aucun rapport de plantage envoyé, sauvegardes dans le dossier personnel | simple et respectueux de la vie privée | pannes plus difficiles à étudier |
| 25 | 27/12 | Un record est gardé même si son fantôme ne peut pas être écrit ; deux fantômes au plus par record | perdre un temps serait pire que perdre son image | aucune |
| 26 | 27/12 | Le profil s'enregistre même dans un dossier personnel suivi par git | il ne contient rien de personnel | aucune |
| 27 | 27/12 | La mesure de cadence n'est exigée que si le moteur de vol peut changer : `cargo tree` de `drone-cabi` et de `drone-runtime` le prouve | elle demande une machine calme, et bloquait des cartes sans rapport avec le vol | une dépendance oubliée ; la preuve est refaite à chaque fusion |
| 28 | 27/12 | Terrain école : préau et bornes de 50 cm | ils donnent l'échelle et les distances | à retirer, sans bouger portiques ni départ |
| 29 | 27/12 | Terrain école : portiques à 25 m du couloir | les leçons 3 et 4 restent sans obstacle | la leçon 5 commence par un virage d'environ 35°, à redresser |
| 30 | 28/12 | Formes en ruine produites par le générateur, avant l'import de modèles 3D | image égale à la collision, rien à changer dans le jeu | formes plus simples que des modèles dessinés |
| 31 | 28/12 | Un modèle importé entre dans la carte comme maillage simple, pas comme contenu de l'éditeur | une carte reste une donnée lisible par le jeu installé | matières moins riches |
| 32 | 28/12 | Physique des rotations inchangée : aucune cause d'erreur n'est prouvée | corriger sans cause prouvée ajusterait des chiffres au hasard | les rotations restent « non calées » |
| 33 | 28/12 | Formes en ruine : dimensions des cassures supposées, réglées à l'œil | aucune mesure publiée cherchée | nombres à changer, avec un nouveau numéro de générateur |
| 34 | 28/12 | Cinq matières de plus (brique, bois, roche, sable, glace) ; une carte n'écrit que celles dont elle se sert | aucune carte existante ne change | rebond et frottement supposés, à revoir avec des sources |
| 35 | 28/12 | Loi « 0,11 + 0,89 × gaz » du contrôleur de moteur non retenue dans le jeu | les bancs la suggèrent, mais les vrais vols TII donnent un décalage trois fois plus petit | réponse à bas gaz peut-être trop faible ; à rejuger avec d'autres données |
| 36 | 28/12 | Intérieurs du soir plus clairs que la réalité | il faut voir où l'on vole | une seule valeur à baisser, la lumière renvoyée par le sol |
| 37 | 28/12 | Pas de contre-la-montre sur un parcours d'un seul passage | osciller dans le portique donnerait des tours de 2 ms | aucun ; le vol libre y reste possible |
| 38 | 28/12 | Drone ou météo modifiés : temps « non classé », jugé sur le contenu et non sur le nom | un fichier renommé ne doit pas tromper le classement | aucun |
| 39 | 28/12 | Une extension officielle est contrôlée par le jeu (empreinte de chaque fichier) avant d'être chargée, en plus de la signature d'Unreal | mesuré : Unreal signale un fichier signé dont un octet a changé, mais le charge quand même | un court temps de contrôle au lancement |
| 40 | 28/12 | Maison des petits drones : fenêtres vitrées seulement, fenêtres ouvertes plus tard | une fenêtre ouverte demande un sol dehors et une limite de zone | une valeur à ajouter |
| 41 | 28/12 | Bando de freestyle : l'ancien tracé reste en place ; un trou de dalle plus large est à l'essai, avec un critère écrit avant les vols (aucun choc, 0,40 m d'écart au plus) | l'ancien tracé demande de retourner la poussée juste avant le trou : 2 chocs sur 24 vols. Le premier essai du nouveau s'écarte de 0,58 m : critère manqué | le passage reste risqué à pleine vitesse, comme la notice le dit |
| 42 | 28/12 | Les essais dans Unreal tournent dans un écran virtuel | sans écran branché, tout essai échouait au démarrage ; plus de fenêtre qui s'ouvre pendant que tu travailles | retirer `ecran-virtuel.sh` de `scripts/unreal.sh` |
| 43 | 28/12 | Bando de freestyle : le trou élargi est livré quand même, limite écrite dans sa notice, carte hors du catalogue | 0 choc sur 24 vols contre 3 avec l'ancien ; mais 6 vols sur 24 dépassent les 0,40 m d'écart permis | une seule reprise du tracé est prévue ; ensuite il reste ainsi |
| 44 | 28/12 | Course contre l'ordinateur : un programme isolé par adversaire ; trois adversaires au plus ; vols enregistrés en secours ; tracé rangé à côté de la carte ; jamais classée dans les records | un adversaire planté ne touche pas le joueur, et le lien avec Betaflight reste intact ; le nombre exact dépend d'une mesure dont la règle est déjà écrite | un programme de plus à livrer ; passer aux vols enregistrés si la machine ne suit pas |
| 45 | 28/12 | Mars : air cohérent de la NASA (716 Pa, 223,15 K, 0,017 kg/m³, 233,1 m/s) et 3,73 m/s² ; drone de 5 kg à hélices de 1,21 m ; aucune courbe de Mach inventée, un avertissement au-delà de 0,80 | une valeur mesurée vaut mieux qu'une valeur prolongée : à 5 kg, les hélices restent dans le domaine essayé par la NASA | drone lent à réagir ; si le vrai Betaflight ne le tient pas, seconde fiche de 1 kg, étiquetée « supposé » |
| 46 | 28/12 | Forêt : densité de troncs doublée à moins de 3 m du couloir ; carte refusée si elle ne peut pas poser le nombre de troncs couchés demandé | la sensation de vitesse vient des troncs proches ; en poser moins sans le dire tromperait l'auteur | deux constantes à changer ; l'auteur baisse le nombre à la main |
| 47 | 28/12 | Course : sur un ordinateur sans droit au temps réel, les adversaires rejouent des vols enregistrés | sans ce droit, sous charge, Betaflight perd 1 à 6 % de ses réponses : le vol du joueur en souffrirait | adversaires moins vivants sur ces ordinateurs ; changer une condition |
| 48 | 28/12 | Usines : dalle de rez-de-chaussée en option, d'une seule pièce ; le bâtiment entier monte avec elle de 2 cm [supposé] | sans elle, on voit l'herbe du terrain à l'intérieur ; posée au ras du terrain, elle clignoterait | une constante à changer ; les cartes sans l'option ne changent pas |
| 49 | 28/12 | Forêt : une densité que l'écart entre gros troncs ne permet pas est refusée, avec le maximum possible | la réduire sans le dire donnerait une carte différente de celle demandée | une ligne à retirer dans `check.rs` |
| 50 | 28/12 | Drone à plus de 1 m [supposé] sous le point le plus bas du décor : retour au départ, « Sorti de la carte », tour annulé ; le sol dessiné au loin n'arrête pas le drone | sans cela, il tombe sans fin dans le vide | ajouter un sol solide au loin, dans `world.rs` |
| 51 | 28/12 | Contrôle complet : si un vol n'échoue que par un silence de Betaflight et que la machine était prise ailleurs (plus de 2 cœurs), tous les vols sont refaits seuls, et ce second essai décide | troisième échec dû à la charge ; les limites ne changent pas, et une autre faute reste un échec | retirer la reprise dans `verifier.sh` |
| 52 | 28/12 | Poursuite en forêt avant le duel laser ; dans la poursuite, le drone de tête suit une trajectoire calculée ; places de reprise calculées au chargement de la carte, et non à sa publication | elle demande moins de pièces nouvelles et son drone de tête ne peut pas planter ; aucun format de fichier ne change | un petit temps de calcul au chargement ; les écrire dans la carte plus tard |
| 53 | 28/12 | Duel laser : un seul adversaire, un seul arbitre dans le programme du jeu ; adversaire planté, duel sans résultat ; indisponible sur un ordinateur sans droit au temps réel (exception à la décision 47) | un vol enregistré ne vise pas ; une panne ne doit donner ni victoire ni défaite | mode absent sur certains ordinateurs |
| 54 | 28/12 | Titan : le 5 pouces du jeu avec un préréglage, pas de nouveau drone ; vent limité à 2 m/s, rafales à 3, au-delà la météo est refusée. Lune : une chute de 10 m, sans parcours | l'air dense de Titan porte ce drone avec très peu de gaz ; sur la Lune, sans air, aucune hélice ne porte | un second drone à écrire si le vrai Betaflight ne tient pas le premier |
| 55 | 28/12 | Vent selon la carte : calculé au chargement, pour une direction, sans fichier de plus ; forêt freinée par ses troncs ; pluie, neige et nuit : l'image seulement, 1,5 ms au plus ensemble ; la nuit est une ambiance, pas une météo ; batterie froide et météo changeante viendront après, sans être abandonnées | un fichier de vent par carte serait à refaire à chaque changement ; aucune source ne chiffre l'effet de la pluie sur ce drone | chargement un peu plus long ; la pluie ne change pas le vol |
