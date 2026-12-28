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

Non essayé : retirer `Saved/Paks` des dossiers lus au démarrage.

## Chemins neutres
Dans un espace de montage privé, le moteur est vu en `/mnt/moteur` et le projet en `/mnt/jeu`. Compilation, préparation et empaquetage : code 0, 1 min 49 s. Le jeu démarre ensuite depuis son dossier ordinaire. L'installation du moteur n'est pas modifiée.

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
| `strings … \| grep -q` avec `pipefail` cache une trouvaille | compter avec `grep -c` |

## Taille
Paquet minimal : 509 Mo, dont 262 Mo de contenu du moteur, 193 Mo de programme et 54 Mo de bibliothèques tierces (`NNERuntimeORT`, `MsQuic`). À réduire au lot C en désactivant les plugins inutiles ; gain non mesuré.
