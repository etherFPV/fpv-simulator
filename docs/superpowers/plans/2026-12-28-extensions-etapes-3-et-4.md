# Extensions, étapes 3 et 4 : installer une extension, puis la première gratuite

**But** : le joueur installe, retire et comprend une extension depuis le menu, sans pouvoir abîmer son jeu. Puis une première extension gratuite, « Plein air », prête à publier. **Ce plan ne publie rien.**

**Document** : conception « Extensions (DLC) », approuvée le 27/12/2026, sections 5 à 7 et 9 à 12. S'appuie sur `2026-12-27-extensions-etape-1.md`, `2026-12-27-jeu-empaquete.md`, `docs/etudes/2026-12-27-jeu-empaquete.md` et la décision 39. Règles d'essai : `docs/tests.md`.
**Départ** : `groupe-2` à 3695672.

Légende : [Vérifié] dans le code au départ ; [Mesuré] ; [Supposé] ; **[Utilisateur]** : lui seul décide ou agit.

## Contraintes communes
- Une extension ne contient que des **données** : ni code, ni script, ni bibliothèque, ni conteneur Unreal (`.pak`, `.utoc`, `.ucas`), même signée.
- Rust lit, contrôle et installe. Unreal montre le résultat et n'ouvre jamais un fichier d'extension.
- Un fichier est lu une fois : **les octets contrôlés sont ceux qui servent**. Rien n'est lu pendant un vol.
- **Aucune clé privée** créée pour de vrai, demandée ou rangée dans git. Les essais font une clé jetable dans un dossier temporaire, effacé à la fin.
- Aucun achat, aucun réseau, aucune mise en ligne, aucun téléchargement.
- Rien n'est écrit dans le dossier du jeu. Profils, records et fantômes ne sont jamais touchés.
- Chaque essai est vu échouer une fois, en cassant la règle citée.

## Ce qui existe déjà [Vérifié]
| Élément | État |
|---|---|
| `ContentCatalog` (`drone-runtime/src/catalog.rs`) | manifeste, chemins (`..`, noms Windows, casse), liens, fichiers en trop, tailles, limites ; empreinte BLAKE3 contrôlée à chaque lecture, sur les octets utilisés |
| `drone-headless contenu DOSSIER --sceller` | refait la liste des fichiers et leurs empreintes |
| `drone-map publish … --extension E` | publie une carte pour une extension |
| Jeu | charge un `.dsmap` directement : aucun niveau Unreal à préparer |
| **Manque** | un seul dossier ouvert (`etherfpv.base`), pas d'archive, pas de signature, pas d'écran |
| **Piège** | `DroneSimul.Build.cs` copie **tout** `extensions/` dans le jeu : la première extension y entrerait |

## Décisions de ce plan, modifiables
| Décision | Raison | Si c'est faux |
|---|---|---|
| Pas de conteneur Unreal | Données seulement, et le jeu lit déjà les cartes. `[unreal]` et `base_release` disparaissent, avec les refabrications à chaque version du moteur | Reprendre la section 8 de la conception, qui reste écrite |
| Archive `.dext` : tar compressé par gzip, dans un **ordre imposé** : `extension.toml`, `extension.sig` s'il existe, puis les fichiers du manifeste dans l'ordre de leurs chemins | Chaque en-tête est connu d'avance : le jeu le refait et compare les 512 octets, sans interpréter celui qu'il reçoit. Seul notre outil fait donc une archive acceptée. `flate2` est déjà là ; `tar` s'ajoute | Le zip a deux listes de noms, qui peuvent se contredire |
| Signature des octets du manifeste par ed25519, 64 octets dans `extension.sig`. Pas de bloc `[signature]` | Le manifeste contient toutes les empreintes : le signer signe tout. L'archive ne choisit rien | Un champ dans un schéma 2 |
| Le jeu ne sait que **vérifier**. On signe avec `openssl`, par un script | Aucun code du dépôt ne manipule de clé privée | Une commande à écrire |
| Clés publiques données à la compilation, liste **vide** par défaut | Un jeu compilé depuis le dépôt public refuse tout contenu signé, comme le veut la conception | — |
| Identifiants `etherfpv.*` réservés aux extensions signées | Un inconnu ne peut pas se faire passer pour nous | — |
| Le joueur pose l'archive dans un dossier, le menu la propose | Le jeu empaqueté n'a pas de fenêtre de choix de fichier ; marche à la manette | Ajouter une fenêtre plus tard |
| Communauté, première version : **météos et mondes**, en `.toml` ; les modes sont refusés à l'installation tant qu'aucun menu ne les propose (28/12) | Une carte contient des fichiers binaires. Un drone contient des réglages Betaflight, et la liste autorisée exigée par la conception n'existe pas encore | Ouvrir les drones avec cette liste |
| `[requires] game` ajouté au manifeste, version minimale du jeu | Impossible à ajouter après coup aux jeux déjà installés : ils diraient « champ inconnu » au lieu de « mets le jeu à jour » | Un champ inutile |

La conception impose « une seule carte par extension » à cause des conteneurs Unreal. Sans eux, la raison tombe : plusieurs cartes sont permises.

## Ce que voit le joueur
1. Accueil, « Extensions ». L'écran montre le dossier où poser les fichiers : `~/.local/share/drone-simul/a-installer/`.
2. Chaque archive trouvée : titre, auteur, version, taille, « Officielle » ou « Communauté, non vérifiée ». Puis « Installer ».
3. Chaque extension installée : active, abîmée ou à mettre à jour, avec la raison. Actions : « Retirer » (confirmation : « Tes records sont gardés »), et « Revenir à la version x » s'il y en a une.
4. Contenu retiré mais choisi avant : affiché « manquant » dans l'avant-vol, jamais remplacé en silence.

## Sur le disque
```
~/.local/share/drone-simul/extensions/      ($XDG_DATA_HOME s'il est défini)
  .verrou                 un seul programme installe à la fois
  .en-cours-<n>/          installation en cours ; effacé au prochain lancement
  .retire-<n>/            à effacer ; un reste qui ne s'efface pas est dit et ne gêne rien
  .vue-<id>               dernière version signée installée, gardée après un retrait
  etherfpv.plein-air/
    etat.toml             version active, version de secours ; remplacé d'un coup
    1.0.0/                contenu contrôlé, jamais modifié ensuite
```

**Installer**, dans cet ordre :
1. Prendre le verrou. Ouvrir l'archive sans suivre de lien, fichier ordinaire seulement.
2. Lire le manifeste (4 Mio au plus) et la signature **en mémoire**. Fixer le statut. Contrôler manifeste, version du jeu et limites. Un disque plein se voit à l'écriture, sans dégât. **Rien n'est encore écrit.**
3. Lire toute l'archive une première fois sans rien écrire : noms, tailles, empreintes, fin. Puis extraire dans `.en-cours`, fichier par fichier : nom attendu, taille exacte, empreinte calculée au passage. Création seulement, jamais d'écrasement.
4. Exiger la fin de l'archive, sans octet en plus. Rouvrir le dossier par `ContentCatalog::open` et `check_all`.
5. `fsync` des fichiers et des dossiers, renommer en `<id>/<version>`, `fsync` du parent.
6. Remplacer `etat.toml` par un fichier temporaire renommé. **L'extension n'est installée qu'ici.**

Arrêt avant l'étape 6 : l'ancienne version reste active. Au lancement suivant, le jeu efface `.en-cours`, `.retire` et les versions absentes de `etat.toml`, sous le verrou.

**Retirer** : renommer le dossier de l'extension en `.retire`, d'un coup, puis l'effacer. Une coupure laisse un reste, effacé au lancement.

**Version plus ancienne** que celle active ou déjà vue : jamais installée sans une confirmation à part. **Lien ou disque monté** à la place d'un de nos dossiers : le lien n'est pas suivi, le montage fait refuser, rien n'est effacé derrière.

**Au lancement** : pour chaque extension, signature vérifiée de nouveau, manifeste, présence et taille des fichiers. L'empreinte de chaque fichier est contrôlée au chargement, avant usage (décision 39). Un problème ne touche que son extension : le jeu démarre et le dit.

## Menaces et réponses
| Attaque ou panne | Réponse | Essai |
|---|---|---|
| Chemin `../`, absolu, nom Windows, casse en double | règles du manifeste, déjà là, et nom attendu imposé | une archive par cas |
| Lien, lien dur, tube, périphérique, en-têtes tar étendus | seul le type « fichier ordinaire » passe | une archive par type |
| Même nom deux fois | l'ordre imposé refuse le second | oui |
| Bombe de décompression | lecture bornée par la taille déclarée ; 4 Gio en tout ; total déclaré de 100 fois l'archive au plus | 1 Gio de zéros : refus, moins de 64 Mio de mémoire |
| Bombe de dossiers : 134 Ko, 1,2 million de dossiers [Mesuré à la relecture] | 8 niveaux et 2 000 dossiers au plus ; sans signature, 200 fichiers et un manifeste de 256 Kio, vérifié avant d'être interprété | oui ; 23 Mio de mémoire au pire essayé [Mesuré] |
| Code : `.so`, `.pak`, `.uasset`, script | types permis : `.toml`, `.json`, `.txt`, `.md`, `.dscol`, signé ou non | oui |
| Archive échangée entre l'écran et l'installation | l'empreinte du manifeste montré est redonnée à `install` | oui |
| Reste de n'importe quel type dans la racine | effacé sans suivre de lien, jamais bloquant | 5 types, 6 places |
| Vieille version signée, après un retrait ou un état abîmé | refus : la plus haute version vue est gardée | oui |
| Données après la fin, archive coupée | refus | les deux |
| Signature fausse, manifeste changé après signature, clé inconnue ou révoquée | refus, sans retomber en « communauté » | quatre cas |
| Extension non signée nommée `etherfpv.x`, ou « drone calé » annoncé sans signature | refus | oui |
| Fichier changé après l'installation, même taille | refus de ce contenu au chargement | un octet |
| Lien posé dans le dossier installé | déjà refusé par `O_NOFOLLOW` et la liste | oui |
| Jeu tué, disque plein | ancienne version intacte | arrêt à chaque étape ; petit disque en mémoire, plein à chacun des 4 fichiers écrits |
| Deux jeux installent ensemble | verrou, message « installation en cours » | oui |
| Version plus ancienne posée par erreur | refus, sauf « Revenir » | oui |

**Hors de portée** : quelqu'un qui peut déjà écrire dans le dossier personnel et modifier le jeu lui-même.

**Trou connu, avant toute version publique** : Unreal monte seul ce qu'on pose dans `Saved/Paks` [Mesuré]. Nos extensions n'y passent pas, mais un inconnu peut demander au joueur d'y mettre un fichier. La tâche P5 le ferme : **obligatoire avant toute version publique** (décision 56).

# Étape 3, partie Rust seule
Ne touche pas `Plugins/`. Peut commencer tout de suite.

## Tâche R0 : vérifier avant d'écrire
- [x] La crate `tar` ne sert qu'à **fabriquer** les en-têtes attendus : aucun en-tête reçu n'est interprété, sauf la taille du manifeste, bornée.
- [x] `cargo deny` accepte `tar` et `ed25519-dalek` avec leurs dépendances ; aucune licence ajoutée à la liste sans raison écrite.
- [x] Version du jeu : celle de l'espace de travail Rust, `drone_install::GAME_VERSION`, aujourd'hui 0.1.0. À monter à la première version publique.
- [x] Modes, leçons, météos et mondes : nombres finis et bornés, listes et textes bornés, déjà dans les lecteurs. Corrigé : une phrase de refus pouvait contenir des caractères cachés. Essai `strangers.rs` : 12 000 fichiers abîmés au hasard, chaque ligne remplacée par 16 valeurs pièges, fichiers profonds ou immenses, et mondes aux coins des bornes sous les rafales.

## Tâche R1 : plusieurs extensions ouvertes ensemble
Fichiers : `drone-install/src/library.rs` ; `drone-runtime/src/catalog.rs` ouvre seulement ce qu'il faut.

- [x] Dossier dont le nom diffère de l'`id` du manifeste : refusé. `etherfpv.base` et `local` : interdits à l'installation.
- [x] Essais : zéro, une, puis deux extensions dont une abîmée ; la base et la bonne restent utilisables. Contenu d'une extension absente : erreur qui la nomme.

## Tâche R2 : signature
Fichier : `drone-install/src/keys.rs`, crate nouvelle, pour ne pas alourdir `drone-runtime`.
- [x] Message signé : `drone-extension/1`, un octet nul, puis les octets exacts du manifeste. Vérification stricte de la crate.
- [x] `DRONE_CLES_PUBLIQUES=<fichier>` à la compilation : nom, clé publique, révoquée ou non. Absent : liste vide. La liste est un argument des fonctions : les essais n'ont rien à recompiler.
- [x] Fichier `extension.sig` présent mais refusé : l'extension est refusée, jamais rétrogradée en « communauté ».
- [x] `scripts/signer-extension.sh DOSSIER CLE` : `openssl`, ajouté à `shell.nix`. Refuse une clé rangée dans un dépôt git ou lisible par d'autres. N'affiche jamais la clé.
- [x] `scripts/controler-paquet.sh` refuse un paquet contenant une clé publique nommée `essai…`, sauf `CLE_ESSAI_PERMISE=1`.
- [x] Essai de bout en bout : clé jetable faite par `openssl` dans un dossier temporaire, signature, vérification, un octet changé, refus.

## Tâche R3 : archive et installation
Fichiers : `drone-install/src/{archive,install}.rs` ; `drone-headless extension faire|installer|lister|retirer|revenir`.

Signatures : `drone-install/src/lib.rs`.

- [x] Même dossier, deux archives identiques à l'octet. Ni nom de compte, ni date, ni chemin de machine dedans.
- [x] Tous les cas du tableau des menaces. Pour chacun : **rien n'a changé** comparé avant et après.
- [x] Arrêt brutal après chaque étape, puis `clean` : l'ancienne version ou la nouvelle, jamais un mélange.
- [x] `scripts/essai-extensions.sh` : 30 installations tuées par KILL à un moment au hasard, graine affichée.
- [x] Même version déjà installée : « déjà installée » si elle est intacte, réparée si elle est abîmée.
- [x] Retirer, réinstaller : mêmes octets, donc même `map_hash` et records retrouvés.
- [x] Un octet changé dans le tar, un sur treize essayé : toujours refusé. Pas d'essai au hasard de 60 s : aucun en-tête n'est interprété.

## Tâche R4 : API C
Fichiers : `drone-cabi`, en-tête, `essai.c`. Prendre le numéro d'API suivant **au moment de la fusion** : d'autres branches l'augmentent aussi.
- [x] Version 15. `open_library` reçoit aussi le dossier des extensions, nul pour la base seule ; `open_catalog` ne change pas, donc le plugin non plus. Les contenus de toutes les extensions sortent dans la même liste.
- [x] `catalog_extensions` : identifiant, titres, version, statut, état, raison, version de secours.
- [x] `clean_extensions`, `list_offers`, `install_extension`, `remove_extension`, `restore_extension` : à appeler hors du fil du jeu ; elles ne touchent pas un catalogue ouvert.
- [x] Code à part pour « contenu abîmé » dans l'état d'un contenu, sans lire le texte du message.
- [ ] Cadence de 1 kHz mesurée : `drone-cabi` change (décision 27).

# Étape 3, partie `Plugins/`
Une seule branche à la fois. Commence quand `Plugins/` est rendu, et après R4, sauf P1.

## Tâche P1 : « Réinstalle le jeu » au refus d'une carte modifiée
Indépendante du reste, à faire en premier. Vu dans le paquet Shipping : « Carte refusée : extension abîmée : data/maps/anneau-10/1.0.0.dsmap/course.json ne correspond plus à extension.toml ». Juste, mais le joueur ne sait pas quoi faire.
- [ ] `DroneGeneratedMap.cpp` (« Carte refusée ») : dans le jeu empaqueté, dire d'abord quoi faire. « Cette carte est abîmée. Réinstalle le jeu. » Le détail technique reste au journal.
- [ ] Même règle pour un drone, une météo ou un mode abîmé : une seule fonction de texte. L'éditeur garde le message technique.
- [ ] Après R4, pour une extension : « Retire puis réinstalle l'extension Plein air. »
- [ ] `essai-paquet.sh`, partie `contenu-change` : relire `refus.png`.

## Tâche P2 : le jeu ouvre les extensions
- [ ] `DroneSimSubsystem` donne le dossier des extensions, appelle le nettoyage, puis ouvre le tout. Option d'essai pour un autre dossier, absente de Shipping.
- [ ] Une extension refusée n'empêche ni le menu ni un vol avec la base.
- [ ] Après une installation ou un retrait : rouvrir le catalogue hors session, une fois finie toute lecture de carte en cours.

## Tâche P3 : écran « Extensions »
Écrit et relié aux menus, avec P2, **jamais compilé ni essayé dans Unreal** : entrée « Extensions » de l'accueil, nettoyage au lancement, catalogue rouvert hors vol, mention « communauté » avant le vol. Reste : compiler, `scripts/ui.sh essai`, images relues, vrai jeu à la manette.

- [ ] Contenu décrit plus haut, français et anglais, manette et clavier, thèmes nuit et jour.
- [ ] Installation en arrière-plan : le menu reste vivant. Actions refusées pendant un vol ou une pause.
- [ ] Titres et auteurs venus d'un inconnu : texte brut, longueur bornée, sans mise en forme.
- [ ] Contenu de communauté : la mention reste visible dans l'avant-vol.
- [ ] Essais des menus avec un faux simulateur : installer, échec, retirer, revenir, contenu choisi puis retiré.

## Tâche P4 : essai comme chez un joueur
`scripts/essai-paquet.sh`, version Shipping compilée avec une clé publique **jetable**, dans un dossier de compilation à part.
- [ ] À la manette virtuelle : installer, voler sur une carte de l'extension, quitter, relancer, retirer.
- [ ] Jeu tué pendant l'installation, relancé : le menu s'ouvre, la base vole.
- [ ] Extension abîmée d'un octet, puis dossier effacé à la main : le jeu démarre et le dit. Images relues.
- [ ] Le dossier du jeu ne change pas. Records retrouvés après réinstallation, dès que le jeu les utilise.

## Tâche P5, obligatoire avant toute version publique : fermer `Saved/Paks`
- [x] Fermé (décision 94) : au tout début du démarrage, `Source/DroneSimul/DroneSimul.cpp` donne au moteur le chemin des seuls conteneurs livrés. Essai `saved-paks` en Shipping : les textes du menu remplacés avant, intacts après.
- [x] Sans objet, car c'est possible : signature d'Unreal obligatoire avant toute version publique, et le dire à l'utilisateur.

# Étape 4 : première extension gratuite, « Plein air »
Identifiant `etherfpv.plein-air`, version `1.0.0`, CC BY 4.0, sources dans `extensions/etherfpv.plein-air/`. Gratuite pour toujours.

| Contenu | Pourquoi | État | Avant de l'accepter |
|---|---|---|---|
| Carte `bando-freestyle`, vol libre | grand terrain sans parcours : tour creuse, trous de dalle, halle | contrôle sans problème ; volée sans affichage dans ce décor exact, sur le tracé de `bando-freestyle-course` : 24 graines à 100 % et 12 à 70 %, 12 ouvertures sur 12, aucun choc ; écart au tracé 0,85 m au plus | départ, tour et trou volés dans Unreal ; images relues |
| Carte `boucle-du-club`, vol libre et contre-la-montre | sous-bois, 5 portiques, 3 tours | 24 vols sur 24 sans choc à 100 % ; jamais dans Unreal | 24 vols sur 24 sans choc |

**Pas dedans** :
- `bando-freestyle-course` : son critère n'est pas tenu, elle reste hors catalogue (décision 43).
- `maison` : intérieur pour petit drone, ira avec d'autres pièces dans une extension à elle.
- `terrain-ecole` : sert aux leçons, donc au jeu de base.
- Aucun nouveau drone : les cartes utilisent le 5 pouces du jeu, « non calé ».

La forêt est aujourd'hui sans feuillage. Son plan range le feuillage dans le jeu, pas dans la carte : il arrivera sans changer la carte, ni ses records. **Décidé le 28/12/2026 : « Boucle du club » ne sort pas avant ce feuillage ; d'ici là, « Plein air » n'est qu'un contenu d'essai.**

## Tâche E1 : fabriquer (Rust et données)
- [x] `DroneSimul.Build.cs` : seule `etherfpv.base` entre dans le jeu. `controler-paquet.sh` refuse toute autre extension dans le paquet, avec son cas d'essai. À faire **avant** de créer le dossier.
- [x] `drone-map publish … --extension etherfpv.plein-air`, générateur 1.2.0 ; `check` règles 1.2.0 sans problème ; `map_hash` : bando-freestyle `b3:5f600e93…`, boucle-du-club `b3:146233ec…`, tenus par un essai.
- [x] `extension.toml`, puis `contenu --sceller`. Origine et licence de chaque fichier. `NOTICE` complété.
- [ ] Contrôle « rien de privé » passé aussi sur l'archive finale. Fait à la main sur celle d'essai.
- [ ] Les vols du tableau : boucle du club, 24 sur 24 [Mesuré] ; bando-freestyle reste à voler dans Unreal. Un critère non tenu : la carte sort de l'extension, le critère ne bouge pas.

## Tâche E2 : dans le jeu (Unreal)
- [ ] Les matières des deux cartes sont dans le jeu empaqueté : aucune surface sans image.
- [ ] Paquet Development, 1080p, machine calme : p99 de 16,6 ms au plus sur chaque carte, comme l'exige la forêt. Repère : bando du jeu, 6,9 ms [Mesuré].
- [ ] Installer, voler, retirer, avec l'archive finale signée par une clé jetable.

## Tâche E3 : dossier de publication, sans publier
- [ ] Archive, empreinte, texte français et anglais, images, licence, limites connues (drone non calé).
- [ ] Liste de ce qui reste à l'utilisateur, ci-dessous.

# Réservé à l'utilisateur
1. Créer la vraie clé ed25519, choisir où la garder et sa copie de secours. Perdue : plus aucune mise à jour possible sans nouvelle version du jeu. Seule la clé **publique** nous est donnée.
2. Signer « Plein air » avec elle.
3. Si P5 échoue : seconde clé, pour Unreal.
4. Toute mise en ligne, et la relecture du contrat d'Epic.

# Ordre et effort
R0 à R4, puis E1 : Rust et données, tout de suite ; E1 modifie aussi `Source/` et l'empaquetage. P1 dès que `Plugins/` est libre, puis P2 à P5, E2 et E3. R1 à R3 peuvent être fusionnées sans rien changer au jeu.

**L'étape 3 est finie** quand P4 et P5 réussissent en Shipping et que chaque ligne du tableau des menaces a été vue refusée. **L'étape 4 est finie** quand le dossier E3 est prêt ; publier est une autre décision.

# Écarts avec la conception, à y reporter
Archives posées dans `a-installer/`, à côté de `extensions/`. Pas de `[unreal]`, de `[signature]` ni de `[[dependency]]` : la base est toujours là. `category`, `languages` et `installed_bytes` : déduits ou inutiles. Plusieurs cartes par extension. Drones de la communauté repoussés. `extension.sig` reste hors de la liste des fichiers : `ContentCatalog` doit l'admettre à la racine, et là seulement.
