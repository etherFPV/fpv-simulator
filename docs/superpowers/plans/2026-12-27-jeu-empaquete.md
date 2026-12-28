# Jeu empaqueté sur cette machine : plan

**But** : un dossier de jeu qui démarre sans l'éditeur ni le dépôt, vole avec Betaflight et finit un parcours. Puis savoir si un contenu ajouté après coup se charge, sans et avec signature.

**Document** : conception « Extensions (DLC) », approuvée le 27/12/2026, sections 7, 8, 10 et 12 (étape 2). Règles d'essai : `docs/tests.md`.
**Départ** : `main` à fb4219b ; les numéros de ligne en viennent. La tâche 5 les revérifie.
**Hors sujet** : installation d'extensions, manifeste signé ed25519, autres Linux, mise en ligne. **La mise en ligne reste à l'utilisateur** : aucun script de ce plan n'envoie quoi que ce soit.

Légende : [Mesuré] ici ; [Lu] dans le moteur 5.9 installé ; [Estimé], à remplacer par une mesure en tâche 11.

## Contraintes communes
- Le jeu lancé par l'éditeur ne change pas : mêmes vols, mêmes chemins, mêmes essais.
- Rien n'est écrit dans le dossier du moteur ni dans celui du jeu. Moteur : `-NoUBA`, réseau isolé pour les essais.
- Un seul Unreal à la fois : `scripts/empaqueter.sh` prend le même verrou `unreal.verrou` que `scripts/unreal.sh`, et le même code 3 si l'attente échoue.
- Aucun `.uasset`, clé, paquet ou fichier d'Epic dans git. Travail dans `travail/paquet/`, déjà ignoré.
- Chaque essai est vu échouer une fois, en cassant la règle citée.

## Ce qui est établi
| Question | Réponse |
|---|---|
| Peut-on faire une version Shipping ? | Les pièces sont là [Lu] : `UnrealGame-Linux-Shipping` et son `.target`, configuration déclarée dans `BaseEngine.ini:4021`, `RunUAT.sh`, `UnrealPak`, compilateur fourni. **Jamais essayé** : c'est la tâche 1 |
| La signature est-elle possible avec le moteur précompilé ? | Probable [Lu] : la clé publique est compilée dans le module du jeu (`TargetRules.cs:3594`), pas dans le moteur, et Linux accepte la signature (`LinuxEngine.ini:25`). À prouver en tâche 4 |
| Le journal en Shipping ? | Absent. Le remettre demande de recompiler le moteur (`bUseLoggingInShipping`, `TargetRules.cs:1709`). Il faut un fichier de bilan |
| Les options `-ini:` et la carte en ligne de commande ? | Ignorées en Shipping [Lu]. La carte de départ et le mode de jeu passent par la configuration. `-DroneCarte=` reste lue par notre code |
| Où écrit le jeu en Shipping ? | `~/.config/Epic/DroneSimul/Saved/` [Lu], et non le dossier du projet |

## Contradictions relevées
| Texte ou habitude | Constat | Choix, le plus petit |
|---|---|---|
| Conception, section 7 : refus des conteneurs non signés « en Shipping seulement » | Vrai pour `.utoc` (`IoStore.cpp:54`). Pour `.pak`, le contrôle vaut partout dès qu'une clé est compilée | Essais en Shipping seulement, `.pak` et `.utoc` séparés |
| `Config/` porte les réglages du jeu | Non suivi par git, avec un jeton local | Le paquet utilise `empaquetage/Config/`, nouveau, suivi, écrit à la main. `Config/` n'y entre jamais |
| `ModelContextProtocol` et `AllToolsets` activés dans `DroneSimul.uproject` | Le premier est de type Runtime, actif par défaut et marqué `NoRedist` par Epic : il entrerait dans le jeu | Réservés à l'éditeur (`"TargetAllowList": ["Editor"]`) |
| Vol sans carte choisie | `ReadMesh` (`DroneMap.cpp:173`) lit des données d'éditeur, absentes du paquet | Dans le paquet, toujours une carte du catalogue. Le terrain d'essai reste un outil de l'éditeur |
| « Aucun chemin de machine » | Le programme Unreal contient le chemin relatif du moteur, donc le nom du compte (`UEBuildTarget.cs:7337`) ; la bibliothèque Rust contient 1 020 chemins `/home/…` [Mesuré] | Compiler sous des chemins neutres, tâche 8 |

## Chemins à remplacer
Une seule fonction, `DroneSim::GameFile(EGameFile)`, rend le chemin du dépôt sous `WITH_EDITOR`, sinon celui du paquet. Racine du paquet : `DroneSimul/`.

| Aujourd'hui | Où | Dans le paquet |
|---|---|---|
| `rust/target/release/libdrone_cabi.so` | `DroneSimModule.cpp:33` | `Simulateur/libdrone_cabi.so`, chargée sans copie |
| `Saved/DroneSim/libdrone_cabi-*.so` (copie) | `DroneSimModule.cpp:37` | supprimé : utile seulement quand l'éditeur est ouvert |
| `external/betaflight/obj/main/betaflight_SITL.elf` | `DroneSimSubsystem.cpp:32` | `Betaflight/betaflight_SITL.elf`, exécutable |
| `extensions/etherfpv.base` | `DroneSimSubsystem.cpp:85` | `extensions/etherfpv.base/`, fichiers simples : Rust les lit hors des `.pak` |
| `Saved/DroneSim/<vol>` (`FlightFolder`) | `DroneSimSubsystem.cpp:48` | `FPaths::ProjectSavedDir()` : le dossier du jeu peut être en lecture seule |
| `Saved/DroneSim/carte` (commande d'export) | `DroneMap.cpp:417` | inchangé, outil de l'éditeur |
| `Resources/Polices/*.ttf` | `DroneUiStyle.cpp:64` | même chemin, dans le `.pak`, à déclarer dans `DroneUi.Build.cs` |
| `Resources/Textes/{fr,en}.json` | `DroneUiModule.cpp:49` | idem |
| `/Engine/BasicShapes/*` | `DroneMap.cpp:28,34`, `DroneGeneratedMap.cpp:304,437`, et `DroneWeather.cpp` quand la météo sera fusionnée | à préparer de force : le nom est du texte, Unreal ne le voit pas |
| `/Game/Decor/SM_*`, `MI_*` | `DroneGeneratedMap.cpp:71,90` | idem, choisis par `scripts/decors-du-jeu.py` : un décor créé mais non relié n'est pas emporté ; sans eux, le jeu vole avec des formes simples |
| `/Engine/Maps/Entry` et `ADroneGameMode` | `DroneSimSubsystem.cpp:313`, `scripts/unreal.sh` | carte et mode de départ dans `empaquetage/Config/DefaultEngine.ini` |
| `~/.config/drone-simul` (réglages, radio) | `CalibrationFolder` | inchangé |

Les chemins `travail/captures*` sont dans `DroneUiTests`, absent d'une version Shipping.

## Lots et ordre
| Lot | Tâches | Touche `Plugins/` | Attend | En parallèle avec |
|---|---|---|---|---|
| **A. Preuve**, projet jetable | 1 à 4 | non | rien | B2 |
| **B1. Chemins** | 5 à 7 | **oui** | tâche 2 réussie, `Plugins/` libre | rien d'autre dans `Plugins/` |
| **B2. Outils sans Unreal** | 8 (Rust) et 9 | non | rien | A |
| **C. Paquet complet** | 8 (reste), 10 à 12 | non | A, B1, B2 | rien |

**Une seule branche ouverte à la fois touche `Plugins/`.** B1 est court : le placer après la météo et l’aspect des cartes, avant le lot A des modes de jeu. Il n'ajoute rien à l'API C.
**Relectures** : une après A (faut-il continuer ?), une après C.

# Lot A : ce qui peut tout arrêter
Projet `essais/paquet/` : un module, aucun plugin du jeu, copié sur la forme de `essais/etape0/unreal`. Aucun fichier `Config` du dépôt.

## Tâche 1 : compiler une version Shipping (l'essai le moins cher, 1 à 3 min)
Fichiers : `essais/paquet/{Paquet.uproject, Source/…}`, `essais/paquet/essai.sh`.
- [x] `essais/paquet/essai.sh compiler` : `steam-run …/Linux/Build.sh Paquet Linux Shipping -Project=… -WaitMutex -NoHotReloadFromIDE -NoUBA`. Attendu : code 0 et `Binaries/Linux/Paquet-Linux-Shipping`.
- [x] (sans objet, réussi) **Si cela échoue** : une journée au plus sur la cause. Sinon arrêter le plan et noter les deux issues, moteur compilé depuis les sources ou jeu livré en Development, dans `docs/etudes/`.

## Tâche 2 : empaqueter et lancer (10 à 20 min la première fois)
Le module lit `Simulateur/libdrone_cabi.so` et `Betaflight/`, posés à la main, puis écrit `bilan.txt` (option `-Bilan=`).
- [x] `essai.sh empaqueter` : `RunUAT.sh BuildCookRun -project=… -platform=Linux -clientconfig=Shipping -build -cook -stage -pak -iostore -archive -archivedirectory=… -nodebuginfo -unattended -nop4 -ubtargs=-NoUBA -createreleaseversion=1.0`. Attendu : `BUILD SUCCESSFUL`, un `.pak`, un `.utoc`, un `.ucas`.
- [ ] (ports non relevés : tout a tourné dans `isoler.sh`) Noter ce qu'exige RunUAT sous `steam-run` : .NET fourni, NSS et NSPR, serveur Zen, ports ouverts (`ss -ltnp` pendant la préparation). Un port ouvert sur le réseau : lancer dans `scripts/isoler.sh`.
- [x] Essai `demarre` : le jeu, lancé par `steam-run` dans `isoler.sh`, écrit `ds_get_api=ok`, `betaflight=ok` et `cube_moteur=ok`, puis se ferme en moins de 60 s. Échoue si la bibliothèque manque.
- [x] Vérifier que le droit d'exécution de Betaflight survit à la copie (`test -x`).

## Tâche 3 : un cube absent du jeu de base, sans signature
Plugin de contenu `EssaiCube` (`"ExplicitlyLoaded": true`, désactivé par défaut). Son cube vient d'un glTF de 1 Kio écrit par nous, importé par un script comme dans `scripts/decors.py`.
- [x] Essai `cube-absent` : la liste des conteneurs du jeu de base (`UnrealPak -List`) ne contient pas `EssaiCube`, et le jeu seul écrit `cube=absent`. Sans cela, la suite ne prouve rien.
- [x] Construire : même commande avec `-dlcname=EssaiCube -basedonreleaseversion=1.0`, sans `-build`.
- [x] Essai `cube-charge` : conteneur posé **hors** de tout dossier `Paks` ; le module le monte (`FCoreDelegates::MountPak`), puis le plugin (`AddToPluginsList`, `MountExplicitlyLoadedPlugin`), puis charge le maillage. Attendu : `cube=charge sommets=24`, et le cube sur une image.
- [x] Essai `correctif-de-code` : changer une ligne de C++, refaire **le programme seul**. L'ancien cube se charge encore. C'est le point « à confirmer » de la section 8 (`base_release`) ; noter la réponse.

## Tâche 4 : avec signature
Clé d'essai jetable : `RunUAT.sh CryptoKeys -project=… -updatesigningkey`. **Avant de la créer**, `.gitignore` reçoit `DefaultCrypto.ini` et `Crypto.json`. La vraie clé n'est pas créée dans ce plan.
- [x] Refaire le jeu et le cube signés, puis lancer les cas, chacun avec un `HOME` vide :

| Essai | Cas | Attendu |
|---|---|---|
| `signe-accepte` | jeu signé, cube signé | `cube=charge` |
| `non-signe-refuse` | jeu signé, cube de la tâche 3 | `cube=refuse`, le jeu continue |
| `autre-cle-refusee` | cube signé par une autre clé | `cube=refuse` |
| `octet-change` | un octet modifié dans le `.ucas` | jamais `cube=charge` ; noter si le jeu s'arrête |
| `saved-paks` | `.pak` et `.utoc` non signés dans `~/.config/Epic/Paquet/Saved/Paks/` | non montés |
| `sans-cle` | jeu sans clé, même dépôt dans `Saved/Paks` | **monté** : prouve que l'essai précédent mesure bien la signature |

- [x] (sans objet, réussie) **Si la signature échoue** : le jeu empaqueté reste possible. Aucune version publique n'accepte alors d'extension Unreal ; les données (`.toml`) restent possibles. L'écrire dans la conception, section 13.
- [x] `octet-change` : **attendu non tenu**. Le moteur voit l'erreur mais charge le cube, abîmé. À l'étape 3 : contrôler l'empreinte BLAKE3 **avant** de monter, et écouter l'événement d'erreur du moteur (essayé, étude citée ci-dessous).
- [x] Effacer les clés d'essai. Résultats dans `docs/etudes/2026-12-27-jeu-empaquete.md`.

# Lot B1 : le jeu trouve ses fichiers (touche `Plugins/`)
À ajouter, trouvé par le premier empaquetage : `DroneGeneratedMap.cpp:269`, `FStaticMaterial(nullptr, Slot, Slot)` ne compile qu'avec l'éditeur. Fait dans le lot B1.

## Tâche 5 : `GameFile`
Fichiers : `DroneSimLibrary.h`, `DroneSimModule.cpp`, `DroneSimSubsystem.cpp`, `DroneSimTests.cpp`.
- [x] Refaire la recherche des chemins et compléter le tableau : `grep -rnE 'ProjectDir|InProject|/Engine/|/Game/|GetBaseDir' Plugins`.
- [x] Essai Unreal `Chemins` : dans l'éditeur, les trois chemins du dépôt sont ceux d'aujourd'hui et existent.
- [x] Message d'erreur du paquet : « Fichier du jeu absent : … », sans parler de `scripts/unreal.sh`.
- [ ] `scripts/unreal.sh essai`, `essai-base`, `essai-menus` : réussis, comme avant.

## Tâche 6 : aucune option d'essai dans le programme Shipping
Remplace « bilan lisible en Shipping » (`-DroneBilan`), abandonné : ce serait une option d'essai de plus dans le jeu livré.
- [x] `DroneTestOptions.h` : `DRONE_TEST_FLAG` et `DRONE_TEST_VALUE` pour les options d'essai. En Shipping, leur nom n'est pas compilé. Restent les options du joueur : `-DroneCarte=`, `-DroneModele=`, `-DroneMeteo=`, `-DroneMode=`, et l'affichage `-DroneUiJour`, `-DroneUiLangue=`, `-DroneUiTexte=`.
- [x] `controler-paquet.sh` lit la liste des options dans le code et les cherche dans le programme ; il échoue s'il ne sait pas lire ses textes.
- [x] Vu sur un vrai programme Shipping : aucune des options d'essai ; seules restent celles du joueur.

## Tâche 7 : ce que Unreal emporte
Fichiers : `DroneSim.Build.cs`, `DroneUi.Build.cs`, `DroneSimul.uproject`.
- [x] (écrit dans `Source/DroneSimul/DroneSimul.Build.cs`, sans toucher `Plugins/`) `RuntimeDependencies`, pour une cible `Game` seulement : bibliothèque, Betaflight et `extensions/` en fichiers simples (`NonUFS`) ; polices, `OFL.txt` et textes dans le `.pak` (`UFS`).
- [x] Outils de l'éditeur absents du jeu : le paquet a sa propre fiche, `empaquetage/DroneSimul.uproject`, qui coupe les plugins du moteur actifs par défaut. `DroneSimul.uproject` ne change pas.

# Lots B2 et C : le vrai paquet
## Tâche 8 : `scripts/empaqueter.sh`
Usage : `scripts/empaqueter.sh [Shipping|Development]`, sur un commit propre. Sortie : `travail/paquet/sortie/`.
- [x] Copie du projet par `git archive` puis `rsync -c` vers `travail/paquet/projet/` : ni `Config/`, ni fichier non suivi, ni `.git`. Y ajouter `empaquetage/Config/` et `Content/Decor/` (échec clair si `scripts/decors.sh` n'a pas été lancé).
- [x] `empaquetage/Config/DefaultEngine.ini` : carte `/Engine/Maps/Entry`, mode `DroneGameMode` (TAA et nuages sont réglés par le code). `DefaultGame.ini` : `/Engine/BasicShapes` toujours préparé, décors reliés seulement, carte `Entry`, cultures `fr` et `en`. Pas de `DefaultInput.ini` : le jeu lit les touches directement. Les noms de réglages manquants se cherchent sans afficher de valeur ; aucun fichier de `Config/` n'est copié.
- [x] **Chemins neutres** : dans un espace de montage privé (`unshare`, comme `isoler.sh`), le moteur devient `/mnt/moteur`, le projet `/mnt/jeu`, les sources Rust `/mnt/cargo`. Rien ne change hors de ce processus.
- [x] Rust (`scripts/composants.sh`) : dossier de compilation à part, `CARGO_PROFILE_RELEASE_STRIP=debuginfo`, `--remap-path-prefix` pour le dépôt et `~/.cargo`. Attendu : `strings libdrone_cabi.so | grep -c /home/` rend 0, contre 1 020 [Mesuré] ; bibliothèque de 3,0 Mo au lieu de 29,7. `scripts/essai-c.sh vol` réussit avec elle.
- [x] Autres Linux : Unreal exige la glibc 2.28 [Mesuré], c'est la base. La bibliothèque est liée pour elle par `cargo zigbuild` (2.39 avant). Betaflight est lié en statique (2.43 avant) ; les chemins `/nix/store` qui restent dans son texte sont recouverts. Les deux volent sous `steam-run`. Le jeu n'a été essayé sur aucun autre Linux.
- [x] Lanceur `jouer.sh`, dans le paquet : `steam-run` sous NixOS, sinon lancement direct « non essayé ».

## Tâche 9 : Betaflight et licences
Betaflight reste un **programme séparé**, lancé par le jeu et joint par le réseau local. Il n'est ni lié, ni dans un `.pak`, ni signé, ni protégé. Le joueur peut le remplacer.
- [x] Dans `Betaflight/` : programme, `LICENSE` (GPL-3.0), `LISEZMOI.txt` : version 2026.12.2, commit f2dcc029b, aucune modification du code, adresse d'origine, nom de l'archive des sources, façon de recompiler.
- [x] À côté du paquet : `betaflight-2026.12.2-sources.tar.gz`. Contenu : sources exactes, sous-modules utilisés (`libcanard`, `mavlink`, `src/config`), `build-betaflight.sh`, `shell.nix` (nixpkgs figé), sources et correctifs de la glibc. Sans `obj/`, ni journaux git (`.git/logs` contient le nom de l'utilisateur). Taille : 44 Mo [Mesuré].
- [x] `scripts/composants.sh essai` : dossier vide, réseau coupé, suivre la recette du `LISEZMOI.txt` à la lettre ; le programme obtenu est **identique à l'octet près** à celui livré, qui vole. Le `Makefile` lit sa version dans git : elle est donnée sur la ligne de commande.
- [x] Dossier `LICENCES/` (textes d'Unreal ajoutés au lot C), dont l'absence d'un fichier fait échouer l'empaquetage :

| Élément | Licence | Fichier |
|---|---|---|
| Code du jeu | Apache-2.0 | `LICENSE`, `NOTICE` |
| Contenu de base, drone de référence (TII Racing) | CC BY 4.0 | `NOTICE`, `extension.toml` |
| Police B612 | OFL 1.1 | `OFL.txt` |
| Betaflight et ses sous-modules | GPL-3.0 et les leurs | `Betaflight/LICENSE`, archive |
| Bibliothèques Rust | MIT, BSD, Apache, MPL-2.0, etc. | `RUST.txt`, par `cargo-about`, avec l'adresse des sources |
| Images et modèles Poly Haven | CC0 | mention, non obligatoire |
| Unreal Engine et ses bibliothèques | contrat d'Epic | mention demandée par le contrat, textes de `Engine/Source/ThirdParty/Licenses` des éléments livrés |

- [ ] **Avant toute mise en ligne, par l'utilisateur** : relire le contrat d'Unreal (mention, déclaration de distribution, code d'Epic interdit sous licence GPL). Ceci n'est pas un avis juridique.

## Tâche 10 : rien de privé dans le paquet
Fichier : `scripts/controler-paquet.sh <dossier>`, lancé à la fin de `empaqueter.sh` ; un échec renomme le paquet en `REFUSE-…`.
- [x] Un `.pak` compressé cache son texte : extraire d'abord (`UnrealPak -Extract`), et contrôler aussi le dossier préparé avant compression pour les `.ucas`. Chercher en ASCII **et** en UTF-16, avec `strings -a` et `strings -a -el`.
- [x] Refus : `/home/`, `/Users/`, chemin du dépôt, `/nix/store/` ; nom du compte, de la machine, adresse de `git config` (le nom est celui, public, de l'organisation) ; `SecurityToken`, `Bearer`, clés privées ; les valeurs des clés `*Token*`, `*Password*`, `*Secret*` du `Config/` local, comparées en mémoire et **jamais affichées**.
- [x] Refus de fichiers : `Crypto.json`, `DefaultCrypto.ini`, `*.debug`, `*.sym`, `*.pdb`, `Saved/`, `Developers/`, `Collections/`, `theory-local`, `catalog-local`, `ModelContextProtocol*`, `*Toolset*`. Liste attendue du premier niveau, tout le reste est refusé.
- [x] Une exception est écrite avec le fichier, le texte et la raison ; jamais un motif général.
- [x] Essai `fuites` (`scripts/controler-paquet.sh essai`, 59 cas, environ 20 s) : faux paquet propre, accepté ; puis un cas par règle, dont un faux jeton dans un `.ini` **à l'intérieur** d'un `.pak` et un chemin en UTF-16 : chacun refusé. Le message donne le fichier et la règle, pas la valeur.
- [x] Après relecture : noms de fichiers et de dossiers, liens qui sortent du paquet, contenus compressés, archive des sources, jetons JSON et GitHub. Sans valeur secrète lue dans `Config/`, le contrôle échoue.
- [x] `scripts/essai-empaqueter.sh` : échec toujours expliqué, arrêt de tous les descendants d'Unreal, verrou tenu jusqu'à leur fin, `jouer.sh` lancé par un lien.
- [ ] Au lancement : `ss -ltnup` dans le réseau isolé ne montre que les ports de Betaflight.

## Tâche 11 : le jeu empaqueté vole et finit un parcours
Les vols automatiques se font avec le paquet `Development`, même contenu et mêmes chemins, bilan au journal. Le paquet Shipping, sans option d'essai, est contrôlé au démarrage et au menu.
Fichier : `scripts/empaqueter.sh essai`. Paquet déplacé hors du dépôt, en lecture seule, `HOME` vide, `isoler.sh`, son factice, délai de 300 s.
Essai : `scripts/essai-paquet.sh JEU`, jeu copié hors du dépôt, en lecture seule, dossier personnel vide, réseau isolé, écran virtuel.
- [x] Shipping, par la manette virtuelle : menu, autre drone choisi, vol en contre-la-montre, pause. Les choix sont relus dans le dossier du joueur ; le dossier du jeu ne change pas ; aucun Betaflight ne reste.
- [x] Shipping sans Betaflight, sans contenu, sans simulateur : aucun vol, et le menu dit ce qui manque et quoi faire (textes relus sur les images).
- [ ] Development : pièce (2 portiques, 4 traversées, 0 choc), bando et ses décors, deux tours classés.
- [ ] Records dans le dossier du joueur : attend que le jeu utilise l'API C des records.
- [ ] Shipping : jeu dans un dossier avec espace et accent, lancé par un lien ; jeu tué net en vol, aucun Betaflight ne reste ; carte ou simulateur modifié d'un octet, refus lisible ; réglages impossibles à enregistrer, le menu le dit.
- [x] Images par seconde : voir ci-dessous.
- [ ] Mesurer la première image, la taille, les durées. Remplacer les estimations ci-dessous.

### Images par seconde [Mesuré, 28/12/2026]
Bando du jeu, 1920x1080, écran virtuel, sans synchronisation, Radeon 890M. Millisecondes : médiane / p99 / pire.

| Lancement | Image | Carte graphique |
|---|---|---|
| Paquet, 3 passages | 5,66 à 5,68 / 6,7 à 6,9 / 10 à 12 | 5,22 à 5,24 / 6,1 à 6,2 / 7,0 à 7,4 |
| Éditeur, avec décors, 1 passage | 5,76 / 9,0 / 57 | 5,27 / 6,6 / 7,7 |
| Éditeur, sans décors, 4 passages | 4,86 à 4,91 / 6,3 à 6,8 / 60 à 74 | 4,40 à 4,43 / 4,7 à 4,8 / 5,2 à 5,4 |

- Le paquet tient environ 175 images par seconde, comme l'éditeur ; ses pires images sont bien plus courtes.
- Limites : paquet Development, car Shipping n'a pas les options de mesure ; caméra sans drone, ni physique ni Betaflight. Sans `Content/Decor`, l'éditeur ne montre pas les décors et paraît plus rapide : ne pas comparer.
- Ombres virtuelles : le jeu tourne sans. Forcer `r.Shadow.Virtual.Enable` à 0 ne change rien ; le forcer à 1 porte la carte graphique de 5,2 à 6,6 et 7,2 ms (2 passages, machine peut-être chargée : ordre de grandeur). `GPU/ShadowDepths` prend 0,33 ms, contre 0,6 à 0,7 avec elles.

## Tâche 12 : finir
- [ ] `scripts/verifier.sh complet`, `scripts/productivite.sh`, relecture indépendante, demande GitHub.
- [ ] L'essai du paquet n'entre pas dans `verifier.sh` : il se lance en fin d'étape et avant une version. `docs/tests.md` et `README.md` le disent.
- [ ] Mettre à jour la conception (sections 7, 8 et 13), `docs/decisions.md` et la feuille de route.

# Taille, durée, place
| Élément | Valeur |
|---|---|
| Programme Shipping générique d'Epic | 360 Mo [Mesuré], symboles compris peut-être |
| Paquet complet, installé puis compressé | 0,5 à 1 Go ; 200 à 400 Mo [Estimé] |
| Premier empaquetage du jeu, puis les suivants | 15 à 30 min ; 4 à 8 min [Estimé] |
| Temps machine : lot A, B1, C | 1 h ; 30 min ; 1 h 30, soit **environ 3 h**, le double si des reprises [Estimé] |
| Place de travail | 10 à 20 Go [Estimé] ; 648 Go libres sur `/data` [Mesuré]. `empaqueter.sh` refuse sous 30 Go libres et ne garde que la dernière sortie |

# Décisions prises, modifiables
1. La preuve se fait dans un projet jetable : elle n'attend pas `Plugins/` et peut commencer tout de suite.
2. Shipping seul est livré ; Development sert à chercher une panne.
3. Sauvegardes dans `~/.config/Epic/DroneSimul/`, emplacement du moteur, tant que rien ne justifie de le changer.
4. Pas de vraie clé de signature avant l'étape 3. Où la garder est une décision de l'utilisateur.
5. Pas de rapport de plantage envoyé à Epic (`IncludeCrashReporter=False`, valeur du moteur).
