# Jeu empaqueté : résultats de l'essai jetable

Date : 28/12/2026. Projet d'essai minimal, hors du dépôt, sans le plugin du jeu. Unreal Engine 5.9 précompilé, NixOS, version Shipping, lancée par `steam-run` dans un réseau isolé, avec un dossier personnel vide. Plan : `docs/superpowers/plans/2026-12-27-jeu-empaquete.md`, lot A.

## Réponses

| Question | Réponse | Preuve |
|---|---|---|
| Une version Shipping se compile-t-elle ? | **Oui** | programme de 193 Mo, moins d'une minute |
| S'empaquette-t-elle ? | **Oui** | `RunUAT BuildCookRun`, 40 s ; `.pak`, `.utoc` et `.ucas` |
| Démarre-t-elle ? | **Oui** | ouvre la carte, affiche une image, se ferme seule, code 0 en 12 s |
| Charge-t-elle notre bibliothèque Rust ? | **Oui** | `ds_get_api` répond, version 8 |
| Lance-t-elle Betaflight ? | **Oui** | encore en marche après 2 s. Pas de vol dans cet essai |
| Un cube absent du jeu se charge-t-il, sans signature ? | **Oui** | aucune trace de lui dans le jeu de base ; sans son conteneur : absent ; avec : 24 sommets, 100 × 60 × 30 cm, visible à l'image |
| Après un correctif de code seul ? | **Oui** | programme recompilé, contenu de base identique : l'ancien cube se charge |
| Avec signature ? | **Oui, avec un contrôle à ajouter** | voir « Signature » |
| Sans nom de compte ni dossier de la machine ? | **Oui** | voir « Chemins neutres » |

Le jeu complet n'est pas empaqueté : ces réponses portent sur le moteur et l'outillage.

## Signature
Clés d'essai jetables, effacées depuis. Version Shipping, dossier personnel vide à chaque cas.

| Conteneur du cube | Monté par le jeu | Posé dans `Saved/Paks`, sans rien demander |
|---|---|---|
| Jeu **sans** clé, cube non signé | chargé | **chargé tout seul** |
| Jeu avec clé, cube signé par notre clé | chargé | **chargé tout seul** |
| Jeu avec clé, cube non signé | refusé | absent |
| Jeu avec clé, cube signé par **une autre clé** | refusé | absent |
| Jeu avec clé, `.pak` signé mais `.utoc` et `.ucas` non signés | refusé | absent |
| Jeu avec clé, un octet changé dans le `.ucas` signé | **chargé, abîmé** | non essayé |

`Saved/Paks` est le dossier `~/.config/Epic/<jeu>/Saved/Paks/`. Dans tous les cas le jeu continue et se ferme normalement.

**La signature empêche-t-elle le montage automatique ?** Non : elle filtre. Le moteur monte toujours seul ce qu'il trouve dans ce dossier, mais seulement si c'est signé par notre clé. Un contenu étranger, non signé ou signé par une autre clé, est ignoré. Une de nos extensions posée là se charge sans passer par notre catalogue. La clé privée est donc la seule barrière : qui la possède fait charger ce qu'il veut.

**Octet changé.** Le moteur calcule l'empreinte de chaque bloc, voit l'erreur, puis **utilise le bloc quand même** (`IoDispatcherFileBackend.cpp`). Dans l'essai, le cube a perdu son matériau. Il prévient seulement par un événement, que le jeu doit écouter : `FPakPlatformFile::GetPakSigningFailureHandlerData()`. Essayé : 0 bloc refusé avec le cube intact, 1 avec l'octet changé, connu dès la fin du chargement. Coût : une dizaine de lignes.

À faire avant toute version publique qui accepte des extensions :
1. une clé compilée dans le jeu ;
2. l'empreinte BLAKE3 du conteneur contrôlée **avant** de le monter, qui évite de lire un bloc abîmé ;
3. l'événement ci-dessus écouté, pour ce qui change après le contrôle et pour `Saved/Paks` : le jeu refuse le contenu et le dit.

Retirer `Saved/Paks` des dossiers lus au démarrage : fait le 29/12/2026, voir « Jeu installé ».

## Chemins neutres
Dans un espace de montage privé, le moteur est vu en `/mnt/moteur` et le projet en `/mnt/jeu`. Compilation, préparation et empaquetage : code 0, 1 min 49 s. Le jeu démarre ensuite depuis son dossier ordinaire. Les fichiers du moteur ne sont pas modifiés ; les outils d'Epic y laissent des journaux.

| Recherche du compte, de la machine, de l'adresse git et du dossier du dépôt, en ASCII et en UTF-16 | Trouvé |
|---|---|
| Programme compilé sous les chemins ordinaires (témoin) | compte : 2 fois en ASCII, 1 fois en UTF-16 |
| Paquet complet, chemins neutres | 0 |
| Contenu du `.pak`, extrait (1 869 fichiers) | 0 |
| Contenu préparé, avant compression dans le `.ucas` | compte : 1, dans `Metadata/CookedIniVersion.txt`, fichier de travail absent du paquet |

## Autres Linux
Version de la glibc exigée :

| Fichier | Avant | Après |
|---|---|---|
| Programme Unreal 5.9 | 2.28 | 2.28 : c'est la base à tenir |
| Bibliothèques d'Epic | 2.27 au plus | inchangé |
| `libdrone_cabi.so` | 2.39 | **2.28**, par `cargo zigbuild` |
| Betaflight | 2.43 | **aucune** : lié en statique, option `SITL_STATIC` de Betaflight |

Les deux fichiers volent ensemble sous `steam-run`. Aucun autre Linux n'a été essayé : la version exigée ne prouve pas que le jeu y démarre. Betaflight lié avec musl compile, mais ne devient jamais prêt à armer (un seul essai, cause non cherchée). La glibc statique est en LGPL : ses sources sont dans l'archive de Betaflight, qui passe de 24 à 44 Mo.

## Pièges
| Piège | Solution |
|---|---|
| `-skipcookingeditorcontent` fait échouer la préparation : le plugin `Landmass`, actif par défaut, utilise du contenu d'éditeur | ne pas mettre cette option, et désactiver `Landmass` |
| Le serveur de stockage Zen est utilisé par défaut | `bUseZenStore=False` dans `DefaultGame.ini`, cache local par `-AdditionalCookerOptions` |
| Le nom du compte entre dans le programme Unreal, à deux endroits : chemin des bibliothèques et dossier du moteur | compiler sous des chemins neutres |
| Les bibliothèques d'Epic contiennent des dossiers `/home/` de **leurs** développeurs | le contrôle des fuites cherche nos noms partout, et `/home/` seulement dans nos fichiers |
| La fiche `.uplugin` d'une extension est posée à côté du conteneur, hors du `.pak` | donner son chemin à `AddToPluginsList` après le montage |
| `CryptoKeys -updatesigningkey` crée la clé mais laisse `bEnablePakSigning=False` | l'activer à la main |
| `UnrealPak -Extract` échoue sous Linux : il cherche `Paks\Paquet-Linux.pak`, avec une barre inverse | créer un lien qui porte ce nom |
| `UnrealPak -Extract` ne rend pas le contenu du `.ucas` | contrôler le dossier préparé, `Saved/Cooked` |
| Un `.pak` posé sans son `.utoc` et son `.ucas` n'est pas monté : un essai de `Saved/Paks` réussit alors à tort | poser les trois fichiers, et voir l'essai échouer sur un paquet sans correction |
| `strings … \| grep -q` avec `pipefail` cache une trouvaille | compter avec `grep -c` |

## Taille
Paquet minimal : 509 Mo, dont 262 Mo de contenu du moteur, 193 Mo de programme et 54 Mo de bibliothèques tierces (`NNERuntimeORT`, `MsQuic`). À réduire au lot C en désactivant les plugins inutiles ; gain non mesuré.

## Premier paquet du vrai jeu (28/12/2026)
Fait par `scripts/empaqueter.sh`, avec une ébauche du lot B1 appliquée au paquet seulement : sans B1, le jeu ne compile pas en Shipping et ne trouve pas ses fichiers. Lancé hors du dépôt, en lecture seule, dossier personnel vide, réseau isolé, sous NixOS.

| Essai | Résultat |
|---|---|
| Pièce, petit drone | 2 portiques, 4 traversées, 0 choc, comme attendu dans l'éditeur ; lampes, meubles et textes à l'image |
| Bando, 5 pouces | vol, textures à l'image ; 4 modèles de décor chargés, écart de 0,7 cm au plus |
| Betaflight retiré | échec expliqué dans le bilan, fermeture normale |
| Dossier du jeu après chaque essai | inchangé |
| Contrôle « rien de privé » | accepté, après trois refus fondés, ci-dessous |

Taille : 295 Mo, et 44 Mo de sources de Betaflight à côté. Durée : 1 min 50 s à 4 min.

Ce que le contrôle a fait corriger :
- 237 plugins du moteur entraient dans le jeu, dont le registre d'outils de l'éditeur. Une fiche de projet propre au paquet les coupe : 295 Mo au lieu de 567.
- Deux dossiers personnels de développeurs restent dans le programme. Ils sont déjà dans le programme générique livré par Epic : exceptions écrites, par empreinte.
- Les outils d'Epic écrivent leurs journaux et réglages dans le dossier du moteur, y compris pendant l'essai jetable plus haut. `empaqueter.sh` les reçoit maintenant dans une couche en mémoire, jetée à la fin.

Pièges : la préparation du contenu charge le simulateur (`DRONE_SIM_LIB`) et exige le plugin `Cascade`, sans quoi elle échoue.

Limites du contrôle « rien de privé » :
- Il ouvre gzip, zlib, xz, bzip2, zip et zstd, même imbriqués. Il n'ouvre pas Oodle : le contenu des `.ucas` est contrôlé avant compression, dans le dossier préparé.
- Dans les sources de Betaflight et de la glibc, les chemins `/home/` d'autres auteurs sont admis. Nos noms, chemins, jetons et valeurs locales y sont refusés.
- Un secret inconnu, sans forme reconnue et absent de `Config/`, n'est pas vu.

`/Engine/VREditor` n'est plus préparé, et les symboles de `libvulkan.so` sont retirés : 0,5 Mo au lieu de 4,2 [Vérifié sur le paquet du lot B1].

## Lot B1 (28/12/2026)
Le jeu s'empaquette depuis la branche seule. Menu, vol et pause vus à l'écran, avec une manette virtuelle, dans la version Shipping : 291 Mo.

Piège trouvé par cet essai : en Shipping, `UE_CLOG(!Enregistrer(), …)` n'est pas compilé, donc rien n'était enregistré. Ne jamais mettre une action dans une ligne de journal. L'éditeur et la version Development ne montrent pas ce défaut.

Non essayé : une vraie manette, un autre Linux.

## Jeu installé (29/12/2026)
Paquet du groupe 7, lancé comme chez un joueur par `scripts/essai-paquet.sh` : hors du dépôt, dossier personnel vide, écran et manette virtuels. Shipping, sauf mention. 331 Mo, et 44 Mo de sources de Betaflight à côté.

| Contrôle | Résultat |
|---|---|
| Empaquetage | échouait : `decors-du-jeu.py` prenait la Lune, Mars et un filet manga pour des décors à livrer ; corrigé |
| Contenu | `etherfpv.base` seule ; contrôle « rien de privé » accepté ; Betaflight séparé, avec licence et sources |
| Atelier | batterie changée, drone gardé, volé, retrouvé et revolé après une relance |
| Extensions | météo non signée installée, gardée et volée ; carte signée refusée par le jeu livré, qui n'a pas de clé ; installée et volée avec une bibliothèque qui connaît la clé jetable |
| `Saved/Paks` | un conteneur posé là remplaçait les textes du menu ; plus chargé depuis la décision 94 |
| Pièce, petit drone | décolle et vole |
| Record (Development) | gardé après une relance, avec son fantôme |
| Pannes | carte changée, simulateur abîmé ou absent, Betaflight absent, contenu absent : la raison est dite dans « Avant le vol » ; jeu tué en vol, aucun Betaflight ne reste |

Le jeu livré dit « ton dossier personnel refuse l'écriture » quand le simulateur manque ou est abîmé : la phrase est fausse, celle de « Vol impossible » est juste. Non corrigé.

### Images longues
1920 × 1080, écran virtuel, sans attente de l'écran. La machine n'était jamais calme (charge de 2,6 à 11) : durées indicatives. Les causes, elles, sont montrées en changeant un seul réglage à la fois.

| Cas | Médiane / p99 / max (ms) | Images de plus de 20 ms |
|---|---|---|
| Paquet, bando | 5,6 / 6,6 / 10,2 à 11,5 | 0 sur 10 600, deux passages |
| Paquet, anneau | 5,1 / 5,6 / 9,1 | 0 |
| Paquet, bando, 16 calculs sur les 8 cœurs du jeu | 11 à 12 / 30 à 32 / 70 à 79 | 415 et 429 |
| Éditeur, bando | 5,7 / 6,8 à 7,5 / 31 à 33 | 1, à 61,09 s, deux passages |
| Éditeur, bando, ramassage toutes les 20 s | 5,7 / 6,8 / 26 à 35 | 3, à 20, 40 et 60 s, deux passages |

- **Rares images longues de l'éditeur** : le ramasse-miettes d'Unreal, toutes les 61,1 s. Il prend 21 à 28 ms sur une image de 25 à 35 ms. L'éditeur garde 60 000 objets ; l'analyse en prend 5,5 ms, l'origine du reste n'est pas cherchée.
- **Dans le paquet**, le même ramassage prend environ 1 ms : pas d'image longue, rien à corriger.
- **Images longues en série** : le processeur occupé par d'autres programmes. Le fil d'affichage attend alors un cœur 15 à 35 ms par image ; le ramassage est à 0 et la carte graphique reste sous 14 ms.
- Une mesure d'images dans l'éditeur compte donc une image longue par minute qui n'existe pas chez le joueur.
