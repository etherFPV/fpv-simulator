# Extensions (DLC), étape 1 : plan

**But** : chaque contenu du jeu a un identifiant unique, un titre en français et en anglais, et une empreinte contrôlée. Le jeu choisit un drone et une carte par cet identifiant. Un futur module (météo, modes, mondes, atelier) y déclare son contenu en quelques lignes.

**Document** : conception « Extensions (DLC) », approuvée le 27/12/2026, sections 4 à 6, 9, 11 et 12 (étape 1). Règles de test : `docs/tests.md`.

**Départ** : `main`, une fois fusionnées les branches `calage-etape-7`, `interieur-etape-1`, `interface-etape-0` et `examen-etape-a`. Pas de code avant : la tâche 0 vérifie ce que ce plan suppose d'elles.

## Contraintes communes
- Les vols, l'empreinte physique des fiches (`params_blake3`) et le `map_hash` des cartes ne changent pas d'un bit.
- Une seule règle d'identifiant, dans une seule crate. Aucune copie, ni en C++ ni ailleurs.
- Rust lit et contrôle. Unreal reçoit le résultat et ne relit jamais ces fichiers.
- Les octets contrôlés sont les octets utilisés : un fichier est lu une fois, puis vérifié et interprété en mémoire.
- Aucun code pour l'installation, la signature, l'archive, le `.pak` ou l'écran de gestion.
- Aucune dépendance externe nouvelle.

## Ce qui est fixé

**Identifiant** : `<extension>/<nom>`. Chaque partie : 1 à 64 caractères parmi `a-z`, `0-9`, `-`, `_`, `.`, en commençant par une lettre ou un chiffre. `local` désigne les créations de la machine et ne peut pas nommer une extension.

**Dossier de base**, dans le dépôt et plus tard dans le dossier du jeu :

```
extensions/etherfpv.base/
  extension.toml
  data/drones/5inch-6s/{physics.toml, betaflight.txt}
  data/drones/whoop-65-1s/{physics.toml, betaflight.txt}
  data/maps/anneau-10/1.0.0.dsmap/   data/maps/bando/1.0.0.dsmap/   data/maps/piece/1.0.0.dsmap/
```

**Manifeste** : le sous-ensemble utile du format approuvé.

```toml
format = "drone-extension"
schema = 1
id = "etherfpv.base"
version = "1.0.0"
title = { fr = "Contenu de base", en = "Base content" }
author = "etherFPV"
license = "CC-BY-4.0"

[[content]]
kind = "drone"
id = "5inch-6s"
title = { fr = "5 pouces 6S", en = "5-inch 6S" }
path = "data/drones/5inch-6s"        # un fichier, ou un dossier entier

[[file]]                             # à la fin, écrit par la commande de la tâche 4
path = "data/drones/5inch-6s/physics.toml"
bytes = 3890
blake3 = "b3:…"
origin = "création etherFPV"
license = "CC-BY-4.0"
```

| Contenu | Français | Anglais |
|---|---|---|
| `drone`, `5inch-6s` | 5 pouces 6S | 5-inch 6S |
| `drone`, `whoop-65-1s` | Petit drone caréné 65 mm | 65 mm ducted micro drone |
| `drone`, `reference-5inch-6s` | 5 pouces de référence | Reference 5-inch |
| `map`, `anneau-10` | Anneau de 10 portiques | 10-gate ring |
| `map`, `bando` | Bando | Bando |
| `map`, `piece` | Première pièce | First room |

`grand-bando` sert à mesurer l'affichage : il reste un document d'essai, hors de la base.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Une petite crate `content-id`, sans dépendance | `drone-params`, `map-format`, `map-cli` et `drone-runtime` en ont besoin et ne doivent pas dépendre les uns des autres | Déplacer un fichier |
| La « table fixe » de la conception est le manifeste lui-même, lu dans un seul dossier connu | Une table écrite en Rust serait à refaire dès l'étape 3 | Environ 100 lignes de lecture en trop |
| `drone_id` porte l'identifiant **complet**, comme `content_id` d'une carte | Un paquet produit dit d'où il vient ; le document de l'atelier écrit déjà `local/<id>` | Un champ dans chaque fiche |
| Le 5 pouces s'appelle `5inch-6s` partout | C'est déjà le nom de sa fiche, de ses réglages et de l'option du jeu ; `generic-5in-6s` disparaît | Un renommage, impossible sans perte une fois des records enregistrés |
| Les fiches et réglages quittent `config/` pour `extensions/` | Un drone = un dossier, dans la forme exacte d'une future extension | Une vingtaine de chemins à remettre |
| Dossier de base sans sous-dossier de version | Git garde les versions ; le lecteur ignore le nom du dossier reçu | Un chemin dans Unreal |
| Les trois cartes sont des paquets **publiés**, dans le dépôt (0,64 Mo mesuré, 0,6 Mo pour le plus gros fichier) | Les refaire à chaque version du générateur changerait leur empreinte, donc effacerait les records | Les générer à la compilation |
| Titres dans `[[content]]`, pour tous les genres | Un menu liste tout sans connaître chaque format | Les lire dans chaque fichier |
| Ouverture : liste, tailles et noms. Empreinte au chargement du contenu | Démarrage rapide même avec de gros paquets futurs | Tout contrôler à l'ouverture : un appel |
| `category`, `languages`, `installed_bytes`, `[requires]`, `[[dependency]]`, `[unreal]` et `[signature]` ne sont pas lus : champ inconnu, donc refus | Un champ accepté sans effet ferait croire à un contrôle | Les ajouter avec leur module ; `schema = 1` reste modifiable tant qu'aucune extension n'est publiée |
| « Tout est un module déclaré » : modules compilés, activés par des données, appelés dans un ordre fixe. Pas de registre dynamique ni de greffon de code | Audit du modèle Cordis : services, dépendances et retrait propre se transposent ; rechargement en vol et ordre variable casseraient le rejeu exact | Un registre : 400 à 800 lignes estimées |
| Dans l'API C, un genre est un texte (`"drone"`, `"map"`) | Un genre nouveau ne change ni l'en-tête ni la version | Une constante par genre |

## Contradictions relevées
| Sujet | Constat | Choix de ce plan |
|---|---|---|
| Identifiant dans un fichier | Extensions, section 4 : nom court. Atelier : `drone_id = "local/<id>"` ; cartes : `content_id` complet | Court dans le manifeste et les fichiers écrits à la main (`id`). Complet dans un paquet produit |
| Majuscules des cartes | Le document du générateur les accepte pour une carte locale ; celui des extensions les interdit | Interdites à la création et à la génération ; l'existant reste lisible |
| Alphabet | La règle approuvée accepte `.` et `..`, dangereux comme noms de dossier | Première lettre imposée |
| `[[content]]` | Un seul `path` et aucun titre, alors qu'un drone a deux fichiers et qu'un menu veut un titre | `path` peut être un dossier ; `title` ajouté |
| Titres | Modes : `title = { fr, en }` ; mondes : `label`, une seule langue ; cartes : `name`, une seule langue | Celui du manifeste s'affiche. Les plans des modes et des mondes diront s'ils retirent le leur |
| « Le contenu livré suit le même chemin » | Le terrain par défaut du jeu est construit en C++. `terrain-ecole` et `ecole-5p`, cités par les modes, n'existent pas | Terrain gardé pour les essais, hors catalogue. Les deux autres arrivent avec les leçons |
| Météo | `load_weather(toml, graine)` reçoit un texte ; le noyau veut des identifiants | À corriger dans le plan météo : recevoir un identifiant, comme `load_world` |
| Licence | Les fiches sont aujourd'hui sous Apache-2.0, le contenu de base doit être en CC BY 4.0 | `NOTICE` précise : CC BY 4.0 pour `extensions/etherfpv.base` |

## Effet sur l'existant
| Élément | Effet |
|---|---|
| `params_blake3`, `damage_hash` | Aucun : `identity` n'y entre pas |
| `drone_rev` | Inchangé : la physique est la même |
| Journaux déjà enregistrés | Toujours lus : `drone/generic-5in-6s` respecte la forme `<extension>/<nom>` |
| Documents et paquets de cartes en minuscules | Aucun ; ni `map-core` ni sa version ne changent |
| Carte de travail avec majuscules | `list`, `get` et `put` marchent. `generate` et `publish` refusent et donnent la solution : `create` sous un nom en minuscules, à partir du document |
| Paquet déjà publié avec majuscules | Toujours lu et volé par son dossier, jamais réécrit |
| Carte passée de `local/` à `etherfpv.base/` | Seul `manifest.json` change ; `map_hash`, donc les records, non |
| Réglages Betaflight du pilote | Gardés : les dossiers de `Saved/DroneSim` ne changent pas pour les deux drones actuels |

## Points à surveiller
1. Fiche modifiée sans refaire le manifeste : l'essai rapide échoue, nomme le fichier et donne la commande.
2. Fichier oublié dans le dossier (`.swp`, copie) : refus qui le nomme.
3. Contenu inconnu ou abîmé : message clair et vol refusé, jamais un autre contenu à la place.
4. Catalogue libéré pendant qu'une carte ou un drone sert encore : la carte et la session gardent leurs propres données.
5. Conversion de fins de ligne par Git : les empreintes changeraient. `.gitattributes` impose déjà `lf` ; ajouter `*.dscol binary`.
6. Les trois cartes portent « parcours non contrôlé », et le jeu l'affiche. Une version contrôlée sera publiée en `1.1.0` ; à décor et parcours égaux, `map_hash` et records restent.

### Tâche 0 : revérifier après les fusions
- [x] `DS_API_VERSION` vaut 6 et finit par `get_vehicle`. Sinon, cette étape prend le numéro suivant.
- [x] `ENGINE` et `engine` de `maps/tests/*.json` concordent ; `piece.json` est dans sa forme finale.
- [x] Liste des fiches de `config/drones/` et de leurs lecteurs, dont l'outil du calage : `git grep -n 'config/\(drones\|betaflight\)'`. Une fiche de mesure, comme celle du drone de référence du calage, n'entre pas dans la base.
- [x] Noter le `params_blake3` de chaque fiche et les `map_hash` de `anneau-10`, `bando` et `piece` : ce sont les valeurs attendues des tâches 1 et 4.
- [x] `IDroneUiBackend` choisit encore par rang dans une liste : la liaison des menus devra convertir ce rang en identifiant, et enregistrer l'identifiant. Un identifiant enregistré mais absent s'affichera « manquant », au lieu de revenir au premier de la liste.

Relevé du 27/12/2026, `main` à `c1f0941` :

| Contenu | Empreinte attendue |
|---|---|
| `config/drones/5inch-6s.toml`, `params_blake3` | `637dd8bc0267f9663bafddd2dfc41b923c75ec3a756565ffdd847352513f4cf8` |
| `config/drones/whoop-65-1s.toml`, `params_blake3` | `ca105060aaa6af4ef04e8979255cf983b1fbaf168f46010a8545c1c4ed6350d0` |
| `anneau-10`, `map_hash` | `b3:cfa3db3f15c65713d9bf583d6219ec80d66d9cf9d6b5b8997a85abc7af874b0d` |
| `bando`, `map_hash` | `b3:11013664bd4909fa2d1de8777d22d1dce771bb090d736c964c32eb781961eba2` |
| `piece`, `map_hash` | `b3:f31f4cbbb0ca702eeb7d7e90bd8d89b31627e22255629229e3a520f43f9abfde` |

- API 6, terminée par `get_vehicle`. Générateur `1.2.0` dans le code et dans les quatre documents.
- Lecteurs des fiches : essais de `drone-core`, `drone-damage`, `drone-params`, `drone-power`, `drone-runtime`, `drone-bf-link` et `drone-cabi` ; `drone-headless` ; `scripts/essai-c.sh` et `scripts/vols.sh` ; `DroneSimSubsystem.cpp` et `DroneSimTests.cpp`.
- `config/calage/tii-racing.toml` est la fiche de mesure, lue par `drone-compare` : elle reste à sa place, hors de la base. Donc `config/` ne disparaît pas entièrement à la tâche 4.
- La branche `drone-reference` ajoute un troisième drone au jeu : la base aura six contenus, et non cinq. Rien dans le code du catalogue ne dépend de ce nombre.
- `IDroneUiBackend` rend toujours des listes (`Maps()`, `Drones()`) et un choix par rang : la remarque ci-dessus reste à traiter à la liaison des menus.

### Tâche 1 : `content-id`, règle unique
`rust/crates/content-id/src/lib.rs` :

```rust
pub const LOCAL: &str = "local";
pub struct ContentId(/* privé */);          // Clone, Debug, Display, Eq, Ord, Hash
impl ContentId {
    pub fn new(full: &str) -> Result<Self, IdError>;
    /// Sans `/` : contenu de `extension`. Avec : identifiant complet.
    pub fn resolve(text: &str, extension: &str) -> Result<Self, IdError>;
    pub fn as_str(&self) -> &str;
    pub fn extension(&self) -> &str;
    pub fn name(&self) -> &str;
}
pub fn check_part(text: &str) -> Result<(), IdError>;
/// Comme `check_part`, et refuse `local`.
pub fn check_extension(text: &str) -> Result<(), IdError>;
```

Utilisée par : `drone-params/src/check.rs` (`identity.drone_id`), `map_format::Package::new` (`content_id`, à l'écriture seulement), `map-cli` (`create`, `generate`, `publish`), puis `drone-runtime`. `doc-store` et les identifiants internes d'une carte (couches, portiques, retouches) ne changent pas.
- [x] Acceptés : `etherfpv.base/5inch-6s`, `local/a_b`, une partie de 64 caractères. Refusés : `a`, `a/`, `/a`, `a/b/c`, `A/b`, `a/é`, `a/..`, `../a`, `a/.b`, 65 caractères.
- [x] `resolve("bando", "etherfpv.base")` donne `etherfpv.base/bando` ; `resolve("x.y/z", "etherfpv.base")` donne `x.y/z`. `check_extension("local")` est refusé.
- [x] Fiches : `drone_id = "etherfpv.base/5inch-6s"` et `"etherfpv.base/whoop-65-1s"` ; `params_blake3` égal à celui noté. `drone_id = "Autre"` est refusé en nommant `identity.drone_id`.
- [x] `drone-map create Bando` : `INVALID_OP`. Document ancien nommé `Bando`, posé à la main dans le dossier de travail : `list` et `get` réussissent, `generate` donne `INVALID_OP`.
- [x] Paquet ancien portant `local/Bando` : lu. `reference_map_never_changes` : même valeur.

### Tâche 2 : version de la physique
`drone-core/src/lib.rs` : `pub const PHYSICS_VERSION: &str = "1.0.0";`

Règle, écrite à côté : **majeur** si une même fiche et les mêmes entrées donnent un autre vol, donc si des records ne sont plus comparables ; **mineur** pour un ajout neutre par défaut. Elle couvre aussi `drone-power`, `drone-damage` et l'ordre des calculs de `drone-runtime`. Une fiche modifiée a déjà sa propre empreinte : la version ne bouge pas.

L'en-tête du journal reçoit `"physics"`. La lecture ignore déjà un champ JSON de plus : la version du journal ne change pas.

`drone-core/tests/version.rs`, avec `tests/reference.toml`, copie figée de la fiche du 5 pouces : un recalage de la vraie fiche ne doit pas faire échouer cet essai.
- [x] Vol de 2 s sans contact, commandes moteur et vent fixés : position, vitesse, attitude et régimes finaux égaux aux valeurs écrites, à 1e-9 près en relatif.
- [x] Chute de 1 m puis 0,5 s au sol : mêmes grandeurs à 1e-6 près. Pas de comparaison au bit : la bibliothèque mathématique varie d'une machine à l'autre.
- [x] Vérifié en cassant la règle : un terme de traînée changé de 0,1 % fait échouer l'essai. Le message dit d'augmenter la version.
- [x] Journal écrit avant cette étape : rejoué comme avant.

Précisions :
- Écart relatif à la norme de chaque grandeur, avec un plancher d'une unité SI : au repos, une vitesse de 1e-9 m/s n'a pas d'écart relatif utile.
- `tests/reference.toml` est, à l'octet près, le fichier du même nom de la branche `robustesse-moteur`. Elle nomme déjà la version **du jeu** quand un rejeu échoue : ici, l'en-tête reçoit seulement `"physics"`, sans second message.

### Tâche 3 : `ContentCatalog`
`rust/crates/drone-runtime/src/catalog.rs`. Dépendances internes ajoutées : `content-id`, `map-format` ; `serde` et `toml` sont déjà dans l'espace de travail. `Package::from_files(BTreeMap<String, Vec<u8>>)` devient public dans `map-format`.

```rust
pub type Files = BTreeMap<String, Vec<u8>>;     // chemins relatifs au contenu
pub struct Title { pub fr: String, pub en: String }
pub struct Entry { pub id: ContentId, pub kind: &'static str, pub title: Title }
pub struct DroneContent { pub params: DroneParams, pub settings: String }

impl ContentCatalog {
    pub fn open(dir: &Path) -> Result<Self, CatalogError>;
    pub fn entries(&self) -> &[Entry];          // ordre du manifeste
    pub fn drone(&self, id: &ContentId) -> Result<DroneContent, CatalogError>;
    pub fn map(&self, id: &ContentId) -> Result<Package, CatalogError>;
    /// Lit et contrôle tout : essais et commande.
    pub fn check_all(&self) -> Result<(), CatalogError>;
}
/// Refait les `[[file]]`. Un fichier nouveau exige `origin`.
pub fn seal(dir: &Path, origin: Option<&str>) -> Result<(), CatalogError>;

pub enum CatalogError {
    Io(PathBuf, std::io::Error),
    Manifest(String),               // illisible, champ inconnu, valeur refusée
    UnknownSchema(u32),
    Unlisted(String),               // présent, absent du manifeste ; ou lien
    Missing(String),                // listé, absent du disque
    Changed(String),                // taille ou empreinte
    NotFound { id: String, kind: &'static str },
    Content { id: String, reason: String },
}
```

- `schema` est lu avant le reste, comme dans `map-format`.
- Chemins : ASCII, relatifs, sans `..`, sans `\`, sans doublon même en ignorant la casse. Aucun lien suivi. Lecture bornée par `bytes`, 512 Mio au plus.
- Chaque fichier a une origine et une licence non vides. Titres : 1 à 64 caractères affichables, dans les deux langues.
- `drone` : `drone_id` doit égaler l'identifiant demandé. `map` : de même pour `content_id`, et la version du paquet doit égaler son nom de dossier.
- Une table privée `KINDS` associe un nom de genre à sa fonction de contrôle. Un genre absent de la table est refusé à l'ouverture.

`tests/catalog.rs`, sur un petit dossier créé par l'essai :
- [x] Ouverture, liste et lecture d'un drone et d'une carte ; `entries()` garde l'ordre et les titres.
- [x] Un octet changé dans une fiche, à taille égale : `open` réussit, `drone` rend `Changed` avec le chemin, et la carte reste lisible.
- [x] À l'ouverture : fichier en trop, lien, fichier absent, taille fausse, `../x`, `A.toml` avec `a.toml`, identifiant répété (même entre deux genres), `id = "local"`, genre inconnu, champ inconnu, `schema = 2`, origine vide, titre anglais absent. Chacun est refusé par la bonne variante.
- [x] Fiche ou carte dont l'identifiant intérieur diffère : `Content`. Carte demandée comme drone : `NotFound`.
- [x] `seal` deux fois de suite : mêmes octets. Il garde le texte qui précède le premier `[[file]]`. Fichier nouveau sans origine : refus qui le nomme.

Précisions :
- `libc`, déjà dans l'espace de travail, sert à ne pas suivre un lien à la lecture. Aucune dépendance externe nouvelle.
- Module public `drone_runtime::catalog`. `Files` reste privé : aucun appelant n'en a besoin.
- La règle « trois nombres » d'une version sort de `map-cli` et devient `map_format::is_version`, seule copie, utilisée aussi pour l'extension.
- Un contenu doit désigner au moins un fichier listé ; un drone contient exactement `physics.toml` et `betaflight.txt`.
- `check_all` lit aussi les fichiers hors de tout contenu, comme une licence.
- `seal` : un fichier nouveau prend la licence de l'extension. Un `[[content]]` placé après les `[[file]]` serait perdu : refus, rien n'est écrit.
- `Changed` nomme le fichier ; la commande à lancer s'ajoutera à la tâche 4, quand elle existera.

Ajouts après relecture indépendante :
- Limites à l'ouverture : 20 000 fichiers et 4 Gio (conception, section 5), manifeste de 4 Mio, chemin de 200 caractères. Fiche et réglages d'un drone : 1 Mio chacun, noms contrôlés avant lecture.
- Seul un fichier ordinaire est lu, contrôlé une fois ouvert : ni lien, ni tube nommé.
- Chemins : refus des noms que Windows n'accepte pas et de deux noms, dossiers compris, qui ne diffèrent que par la casse. Titres : refus des caractères invisibles ou d'inversion du sens.
- La règle d'identifiant vaut pour une fiche nouvelle. Une fiche lue dans un vieux journal y échappe (`DroneParams::from_recorded`).
- `drone-runtime/tests/version.rs` : second vol figé, par `Sim`, avec matières du décor et hélices abîmées.

Restent ouverts :
- Rien n'oblige à augmenter `PHYSICS_VERSION` quand on recopie de nouvelles valeurs dans un vol figé : seul le message de l'essai le rappelle.
- Les réglages Betaflight d'un drone venu d'un tiers doivent passer par le traducteur à liste autorisée avant toute extension extérieure. Le catalogue les rend tels quels.
- Les tolérances des vols figés n'ont été essayées que sur une seule machine.
- `content-id` accepte `con` ou `a.` : une extension ainsi nommée n'aurait pas de dossier possible sous Windows. À trancher avec la règle approuvée, avant la première extension publiée.

### Tâche 4 : `etherfpv.base`
1. `git mv` des fiches et des réglages, puis chemins des essais, de `scripts/essai-c.sh`, `scripts/vols.sh` et `drone-headless`. Seul `config/calage` reste.
2. `drone-map publish … --extension etherfpv.base` : le paquet porte cet identifiant ; `local` sans l'option. Publier les trois cartes en `1.0.0`, puis les copier dans la base.
3. `drone-headless contenu DOSSIER [--sceller] [--origine TEXTE]` : liste identifiants, genres, titres et version de la physique après `check_all` ; avec `--sceller`, refait d'abord les empreintes.
4. `SitlPaths.config: PathBuf` devient `settings: String` : les réglages contrôlés servent sans relire le disque.
5. `NOTICE`, `README.md` et `.gitattributes`.
- [x] Essai rapide `base_is_intact` : `check_all` réussit et la base liste exactement les six contenus du tableau.
- [x] `params_blake3` et `map_hash` égaux aux valeurs notées à la tâche 0.
- [x] `publish --extension local` et `--extension Mars` : `INVALID_OP`.
- [x] Une valeur changée dans une fiche fait échouer `base_is_intact`, qui nomme le fichier et la commande.
- [x] `scripts/verifier.sh complet` : vols réussis avec les trois drones.

Précisions :
- Troisième drone : `reference-5inch-6s`, `params_blake3` `84cddb45825ad8ca35d422ad2f72505ee04355d50efa4f1b1da13009a9ac7021`. Ordre du manifeste : les trois drones, puis les trois cartes.
- `base_is_intact` fige aussi les trois `params_blake3` et les trois `map_hash`.
- `config/calage` reste : fiche de mesure, hors de la base. `*.dscol binary` est ajouté à `.gitattributes`.
- L'origine de chaque fichier s'écrit à la main dans le manifeste quand un groupe diffère : `--origine` vaut pour tous les fichiers nouveaux, et `--sceller` garde ensuite ce qui est écrit.
- Drone de référence : adapté du jeu TII Racing sous CC BY 4.0, attribution dans `NOTICE` et dans le manifeste.
- `start` de l'API C lit le fichier de réglages avant de lancer Betaflight : un fichier absent est refusé tout de suite, avec son nom, au lieu d'un événement plus tard.
- Unreal : seuls les chemins changent. Le jeu ne vérifie donc pas encore les empreintes ; c'est la tâche 6.
- `--sceller` contrôle tout avant de remplacer le manifeste. Une carte abîmée n'est jamais scellée : remettre ses fichiers, ou publier une nouvelle version.
- Étape 2 : un jeu empaqueté devra copier `extensions/` à côté de lui. Aujourd'hui le jeu lit ce dossier dans le dépôt.

### Tâche 5 : API C, version 7
```c
typedef struct DsContent {
  const char *id;            /* complet */
  const char *kind;          /* "drone", "map" ; ignorer un genre inconnu */
  const char *title_fr;
  const char *title_en;
} DsContent;
typedef struct DsCatalogView { const DsContent *contents; uint32_t count; uint32_t reserved; } DsCatalogView;

int32_t (*open_catalog)(const char *dir, DsCatalog **out, char *error, size_t error_len);
int32_t (*catalog_view)(const DsCatalog *c, DsCatalogView *out);   /* valable jusqu'à close_catalog */
int32_t (*close_catalog)(DsCatalog *c);                            /* NULL accepté */
int32_t (*choose_vehicle)(DsSession *s, uint32_t seat, const DsCatalog *c, const char *id);
int32_t (*open_map)(const DsCatalog *c, const char *id, DsPackage **out, char *error, size_t error_len);
```

- Un `id` sans `/` vise `etherfpv.base`. `open_map` rend le même `DsPackage` que `open_package` : `package_view`, `load_map` et `close_package` ne changent pas.
- `start` : `settings` à NULL prend les réglages du drone choisi par `choose_vehicle`. Un chemin reste accepté. `set_vehicle` et `open_package` restent pour les créations locales et les essais.
- `tests/essai.c` reçoit le dossier de base par `DRONE_BASE`, comme `DRONE_PAQUET`.
- [x] Tailles : `DsContent` 56 (32 avant les ajouts ci-dessous), `DsCatalogView` 16, autres structures inchangées. `ds_get_api(6)` rend NULL.
- [x] Vue : 6 contenus ; le premier est `etherfpv.base/5inch-6s`, « 5 pouces 6S », « 5-inch 6S ».
- [x] `choose_vehicle` avec `whoop-65-1s`, puis avec l'identifiant complet : même `get_vehicle`. `"absent"`, `"anneau-10"` et `"../x"` : `DS_ERROR_FAILED`, message qui cite l'identifiant, et le drone précédent reste choisi.
- [x] `open_map("anneau-10")` : `content_id` complet, version `1.0.0`, 10 passages. La carte se lit encore après `close_catalog`.
- [x] `start` sans réglages après un simple `set_vehicle` : `DS_ERROR_ARGUMENT`. Avec Betaflight : vol complet par `choose_vehicle` et `settings` NULL.

Précisions :
- `close_catalog` ne touche ni aux cartes ouvertes, ni au drone choisi : chacun garde ses données.
- `set_vehicle` oublie les réglages du catalogue : ils ne suivent jamais un autre drone.
- `open_catalog` contrôle les noms et les tailles, et le chargement contrôle les empreintes : un contenu abîmé bloque seul, les autres servent encore. Un fichier absent ou d'une autre taille ne bloque que son contenu.
- Un identifiant de plus de 200 octets est refusé, et le message n'en cite que le début.
- `choose_vehicle` et `open_map` lisent le disque avant de rendre la main : à appeler hors du vol. Le temps de lecture sur le Game Thread se mesure à la tâche 6.
- Unreal compile avec la version 7, sans encore appeler ces fonctions.

Ajouts après relecture, pour les menus :
- `DsContent` porte aussi `version` (de l'extension), `state` (`DS_CONTENT_AVAILABLE`, `_MISSING`, `_REFUSED`), `problem` (le texte) et `calibrated` : 56 octets au lieu de 32.
- `open_catalog` garde dans la liste un contenu incomplet, avec son problème ; les autres servent. Un fichier en trop hors de tout contenu, ou un manifeste faux, refuse toujours l'extension.
- La liste ne lit que le manifeste et les tailles. Une empreinte fausse à taille égale se voit au choix, jamais avant : « disponible » veut dire « présent », pas « contrôlé ».
- `calibrated = true` est un champ facultatif de `[[content]]`, réservé aux drones. Absent : « non calé ». Il est dans le manifeste, pas dans la fiche, pour que la liste n'ouvre aucune fiche ; les six empreintes ne changent pas. Aucun drone de la base ne le porte.
- `looks = ["overcast", "evening"]` est un champ facultatif de `[[content]]`, réservé aux cartes : ambiances proposées, la première par défaut, parmi `clear`, `overcast` et `evening`. Absent ou vide : temps clair. Ambiance inconnue ou répétée : manifeste refusé. API C 12 : `DsContent::looks` et `look_count`.

### Tâche 6 : Unreal
- `UDroneSimSubsystem::Initialize` ouvre `extensions/etherfpv.base` une fois par partie ; `Deinitialize` ferme la session, puis le catalogue. Accès : `const DsCatalog* GetCatalog() const` et `TConstArrayView<DsContent> GetContents() const`. Dossier absent ou abîmé : le jeu s'ouvre, le message l'explique et le vol est refusé.
- `-DroneModele=` et `-DroneCarte=` prennent un identifiant, court ou complet. `-DroneCarte=` suivi d'un chemin absolu ouvre un paquet local, comme aujourd'hui : un identifiant ne commence jamais par `/`. Sans option : `5inch-6s` et le terrain d'essai.
- `ADroneGeneratedMap::Load(const FString& Choice, const DsCatalog* Catalog)`. Plus aucun chemin de fiche ni de réglages en C++.
- Dossier Betaflight : la règle actuelle, avec l'identifiant privé de `etherfpv.base/`. Une autre extension aura `betaflight-<extension>/<nom>`, sans collision possible.
- [x] Essai `DroneSim.Contenus` : 6 contenus, « Première pièce » lu avec son accent, chaque carte s'ouvre et chaque drone est accepté.
- [x] `DroneSim.Vue` parcourt les drones du catalogue, au lieu de deux noms écrits dans l'essai.
- [x] `scripts/unreal.sh essai-base` : `-DroneModele=etherfpv.base/5inch-6s -DroneCarte=etherfpv.base/anneau-10`. Journal « Carte générée etherfpv.base/anneau-10 », puis mêmes contrôles que `essai-carte`.
- [x] `essai`, `essai-petit`, `essai-reference`, `essai-carte` et `essai-interieur` réussissent comme avant. `-DroneModele=absent` : message, aucun Betaflight lancé.

Précisions :
- `GetContents()` rend des `FDroneContent`, copie en texte Unreal de `DsContent`. Un contenu refusé au choix change alors d'état dans cette liste (`MarkRefused`), avec son explication.
- `StartFlight(Drone)` reçoit l'identifiant ; seul `ADronePawn` lit la ligne de commande.
- Mesuré dans le jeu : liste 0,3 à 0,5 ms, choix d'un drone 0,4 à 0,6 ms, lecture de `anneau-10` et `piece` moins de 1 ms, de `bando` 30 ms. La carte se lit au chargement du niveau, avant le vol.
- `essai-base` vérifie aussi `-DroneModele=absent` et `-DroneCarte=absente` : refus nommé, aucun Betaflight.
- `essai-bando` échouait, 4 fois sur 4 avec ce travail comme sans : depuis que le pilote d'essai tient sa hauteur, le drone vole à 12,40 m et passe 15 cm sous le câble, à 12,554 m [Mesuré]. Aucune traversée, aucun défaut du noyau ; l'essai est corrigé (`de3b110`).
- Pas encore donné aux menus : masse, nombre d'éléments, description et longueur d'une carte.
- Point ouvert : une extension d'un tiers peut écrire elle-même `calibrated = true`. À trancher avant les extensions de la communauté.

### Fin
- [ ] Recette « genre de contenu » recopiée en tête de `catalog.rs`, contrat « module de vol » en tête de `sim.rs`.
- [ ] `scripts/verifier.sh complet`, une relecture indépendante, demande de fusion.

## Ajouter un genre de contenu
Exemple de la météo, dont la crate propriétaire (`weather`) lit déjà un texte et ne dépend pas de `drone-runtime` :
1. `catalog.rs` : une ligne dans `KINDS` avec `"weather"`, et une méthode `weather(&self, id)` qui passe les octets contrôlés au lecteur de la crate et vérifie que son `id` court, s'il en a un, est celui du manifeste.
2. Fichiers dans `data/weather/`, un `[[content]]` par contenu, puis `drone-headless contenu … --sceller`.
3. API C : une fonction du module, qui reçoit le catalogue et un identifiant.
4. Un essai : contenu lu, et identifiant intérieur faux refusé.

La liste, les titres, les empreintes et `DsContent` ne changent pas. Un contenu qui en cite un autre utilise `ContentId::resolve(texte, extension du contenu)`.

| Module | Genre | Reste à faire dans son plan |
|---|---|---|
| Météo, mondes | `weather`, `world` | Déclarer `calme` et `terre` ; `load_weather` par identifiant. `load_world` et `load_weather` gardent chacun un choix, combinés à `start` : l'ordre des appels ne change pas l'air. Vent par rotor au journal |
| Modes, leçons | `mode`, `lesson` | Mêmes règles au vol et au rejeu : les portiques sont aujourd'hui suivis hors de `Sim`. Déclarer `ecole-5p` et `terrain-ecole` ; record lié à la version majeure de la physique |
| Atelier | `drone` | Écrire `local/<id>` et décider comment `local` entre dans la liste |
| Examen | `theory` | Extension distincte `etherfpv.telepilote-fr`, après relecture du contenu |
| Menus reliés au jeu | aucun | Lire `GetContents()`. Masse, nombre d'éléments, « calé » et description de carte ne sont pas encore donnés par l'API |

## Ajouter un module de vol
Un contenu (ci-dessus) est une donnée. Un module de vol est du code compilé avec le jeu, qui agit pendant le vol : météo, règles d'un mode, dégâts. Les dégâts suivent déjà ce contrat et servent de modèle.

1. **Absent, il ne change rien** : `Option` dans `SimConfig` ; à `None`, vol identique au bit près. Un essai le prouve.
2. **Place fixe** : son appel est écrit dans `Sim::simulate`, à un endroit choisi et commenté. Jamais d'ordre d'inscription.
3. **État dans `visit`** : tout ce qui change pendant le vol entre dans le point de reprise.
4. **Demandes par `SimCommand`**, donc écrites au journal ; résultats par `EventKind`.
5. **Journal complet** : données, graine et version de la physique suffisent au rejeu, sans le catalogue.
6. **Ni fichier ni catalogue pendant le vol** : tout est résolu et contrôlé à `start`. Une référence absente refuse le départ en la nommant.
7. **Fin de session** : tout est libéré avec elle.

Exemple de la météo :
```rust
// crate weather : calcul pur
impl Weather {
    pub fn new(scenario: Scenario, seed: u64) -> Self;
    pub fn step(&mut self, at: &[DVec3; 5]) -> [DVec3; 5];   // corps et quatre rotors
    pub fn visit(&mut self, fields: &mut Fields);
}
// drone-runtime
pub struct SimConfig { /* … */ pub weather: Option<Weather> }
```

## Hors étape : ce qui évite de se bloquer
| Sujet | Garantie |
|---|---|
| Installation, versions | `open` reçoit un dossier, sans rien supposer de son nom ni de sa place |
| Plusieurs extensions | L'identifiant contient déjà l'extension ; l'API ne montre qu'une liste, d'où qu'elle vienne |
| Signature | Le manifeste donne l'empreinte de chaque fichier : signer ses octets suffit |
| Archive | Le contrôle porte sur le dossier extrait, avec chemins, liens et tailles déjà bornés |
| `.pak` | `[unreal]` est refusé aujourd'hui ; une carte garde son `.dsmap` intact et ses contrôles |
| Écran de gestion | Titre et version sont dans le manifeste ; chaque refus a sa variante d'erreur |
| Données de la communauté | Mêmes lecteurs et mêmes refus ; la liste fermée des genres est `KINDS` |
