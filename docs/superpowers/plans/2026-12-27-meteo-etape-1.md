# Météo, étape 1 : plan

**But** : le drone vole dans un vent qui change avec la hauteur, tourbillonne et souffle en rafales, différent à chaque hélice. Même météo, même graine, même vol : mêmes états au bit près. Sans météo, rien ne change.

**Document** : conception « Module météo », approuvée le 27/12/2026. Règles de test : `docs/tests.md`. Contrats suivis : « Ajouter un genre de contenu » et « Ajouter un module de vol », plan `2026-12-27-extensions-etape-1.md`.

**« Étape 1 » veut dire ici la livraison 1 de la conception**, soit ses étapes 2 à 4. Son étape 1 (air relatif et densité) est déjà dans le noyau.

| Lot | Contenu | Quand |
|---|---|---|
| **A** | Crate neuve `weather` : scénario, vent moyen, turbulence, rafales, air, comparaison à des mesures | Tout de suite, en parallèle du reste |
| **B** | Branchement dans `Sim`, journal, catalogue, API C, Unreal, menu, comparaison en vol | Après les fusions listées à la tâche B0 |

## Contraintes communes
- `weather` : ni thread, ni horloge, ni E/S, aucune allocation en vol. SI, ENU, `f64`.
- Sans météo : états, points de reprise et journaux identiques au bit près à ceux de `main`.
- Vent de météo : 25 m/s au plus. Le noyau refuse au-delà de 50 m/s (`MAX_WIND`) : cette borne ne change pas.
- Même garantie que le noyau : identique au bit près **sur une même machine**. `cos`, `sin` et `ln` peuvent différer d'une machine à l'autre.
- Coût : voir « Budget de temps ».
- Une valeur vient d'une source, ou porte « supposé » ou « à caler ». Aucun réglage pour faire passer une comparaison.
- Lot A : aucun fichier existant modifié, sauf `rust/Cargo.lock`, réécrit par `cargo`. En cas de conflit : garder celui de `main`, puis relancer `cargo check`.

## Valeurs et sources

| Valeur | Origine | État |
|---|---|---|
| `Lu = Lv = h/(0,177 + 0,000823·h)^1,2`, h et L en pieds, **10 < h < 1 000** | [1], 3.7.3.4, figure 10 | Vérifié |
| `u* = 0,4·U10/ln(10/z0)` ; écarts types le long du vent, de travers et vertical : 2,39, 1,92 et 1,25 fois u* | [13], tableau 2, qui cite Panofsky et Dutton 1984 | Vérifié, source secondaire. **Constantes publiées, non calée** |
| Baisse avec la hauteur : `exp(−3·f·z/u*)` le long du vent, `exp(−2·f·z/u*)` pour les deux autres | [14], équations 26 et 27, qui cite Hanna 1982 | Vérifié, source secondaire. Employée avec d'autres constantes que les siennes : supposé |
| `f = 10⁻⁴ s⁻¹` | Latitude moyenne | Supposé |
| `Lw = h` | [1], figure 39 (figure 10 de la norme), droite relue sur l'image ; formule écrite dans [11] | Vérifié |
| Spectres `Φu = σu²·(2Lu/π)/(1 + (LuΩ)²)` et `Φw = σw²·(Lw/π)·(1 + 3(LwΩ)²)/(1 + (LwΩ)²)²` | [1], 3.7.1.2 ; [3] | Vérifié |
| Profil en logarithme | [1], 3.7.3.2, avec z0 = 0,15 pied (4,6 cm) à l'atterrissage, 2 pieds sinon | Vérifié |
| z0 = 0,03 m, terrain ouvert | [4], qui cite Wieringa | Vérifié, source secondaire |
| Rafale en « 1 − cosinus » | [1], 3.7.1.3 : montée seule, puis palier. La norme prévoit aussi la double rampe, notre cas | Forme vérifiée |
| Longueur, intervalle, force des rafales ; préréglages | Conception | Supposé |
| Longueur d'onde minimale 0,5 m ; 64 ondes par famille | Conception | À caler |
| `e = H·611,2·exp(17,62·t/(243,12 + t))` | [5], qui cite le guide n° 8 de l'OMM | Vérifié, source secondaire |
| 287,05 et 461,5 J/(kg·K) | [12] : R = 8,314472 et masses molaires donnent 287,05 et 461,52 | Vérifié par le calcul |
| Borne de 25 m/s | Conception | Supposé |

Sources :
1. Guide de la norme MIL-F-8785C, AFWAL-TR-81-3109, DTIC ADA119421, pages 163 à 188. Il recopie le texte de la norme.
2. Prépublication arXiv 2603.23727 : relue, la formule de `Lw` n'y a pas été retrouvée. Remplacée par [1] et [11].
3. [Documentation MathWorks du modèle de Dryden](https://www.mathworks.com/help/aeroblks/drydenwindturbulencemodelcontinuous.html).
4. Powell et autres, [exposition au vent des stations ASOS](https://www.aoml.noaa.gov/hrd/Powell/ASOS.pdf), NOAA.
5. Vömel, [formules de pression de vapeur](https://cires1.colorado.edu/~voemel/vp.html).
6. Wetz, Wildmann et Beyrich, [AMT 14, 3795, 2021](https://doi.org/10.5194/amt-14-3795-2021), CC BY 4.0.
7. Grant, université Purdue, [doi 10.4231/JP60-BN82](https://purr.purdue.edu/publications/4000), CC0.
8. Stiperski et Calaf, [doi 10.5281/zenodo.6670056](https://zenodo.org/records/6670056), CC BY 4.0.
9. [arXiv 1905.09954](https://arxiv.org/pdf/1905.09954) : cite Patel, puis Watkins et Vino, sur les petits drones.
10. [arXiv 2411.02756](https://arxiv.org/pdf/2411.02756), et [Wilson 2008](https://www.eas.ualberta.ca/jdwilson/jdw_blm08.pdf) : `σw/u*`. Le premier, relu en partie : `(σw/u*)²` moyen de 1,37 à 1,45, donc `σw/u*` d'environ 1,17 à 1,20, et non 1,25 à 1,3 comme écrit d'abord d'après un résumé. Wilson 2008 : page introuvable (404), non relu.
11. [arXiv 2403.12378](https://arxiv.org/pdf/2403.12378), équations E.2 et E.3.
12. [Équation CIPM-2007](https://www.nist.gov/sites/default/files/documents/calibrations/CIPM-2007.pdf) de la masse volumique de l'air humide.
13. Huynh et autres, [turbulence en ville, Oklahoma City](https://ams.confex.com/ams/pdfpapers/101146.pdf). Mesure 2,20, 1,84 et 1,27 sur cinq mâts, de 2,5 à 10 m.
14. Stohl et autres, [FLEXPART, ACP 5, 2461, 2005](https://acp.copernicus.org/articles/5/2461/2005/acp-5-2461-2005.pdf).

**Domaine de la turbulence** : terrain dégagé, et ville au-dessus des toits. Ni forêt, ni sous les toits. Vents vertical et horizontal sans lien, alors que l'air réel a `u'w' < 0`.

Relecture du 27/12/2026 : [4] refusé par le serveur (403), non relu ; z0 reste « source secondaire ».

**Validité pour un drone.** La norme vise des avions à l'atterrissage, entre 3 et 300 m de haut. D'après [9], des mesures près du sol avec de petits drones suivent bien ces spectres, avec un peu plus d'énergie aux basses fréquences ; la limite citée est de 8 Hz. **Sous 3 m, et pour l'écart de vent entre deux hélices distantes de 16 cm, aucune validation n'a été trouvée.** À 20 m/s, une onde de 0,5 m donne 40 Hz : bien au-delà de ces 8 Hz.

## Erreurs et contradictions de la conception

| N° | Constat | Choix de ce plan |
|---|---|---|
| 1 | `turbulence_height_m` descend à 3 m, mais la formule commence à 10 pieds, soit 3,048 m | h borné de 10 à 1 000 pieds. À 3 m : Lu = 23,05 m, Lw = 3,048 m |
| 2 | Rien n'est dit au-delà de 1 000 pieds | Même borne : échelles de 305 m au-dessus ; les intensités, elles, continuent de baisser |
| 3 | `roughness_m` ne changeait que le profil, et la formule de la norme sous-estimait σw 2 fois pour z0 = 0,5 m et 4,5 fois pour 2 m | **Formule de la norme remplacée** après la relecture : intensités en air neutre, proportionnelles à u*, donc à la rugosité. Les échelles de longueur restent celles de la norme [supposé] |
| 4 | `wind_mps` est dit « moyenne », mais les rafales ne font qu'ajouter du vent : la vraie moyenne vaut `U + (G − U)·longueur/(2·espacement)`. Brise : 3,67 m/s au lieu de 3 ; Rafales : 7,86 au lieu de 7 | `wind_mps` est le vent **hors rafale**. L'interface écrit « vent 3 m/s, rafales vers 5 », jamais « moyenne » |
| 5 | Couper à 0,5 m sans dire que faire des ondes plus courtes : 3,9 % de l'énergie de w, 0,5 % de celle de u | Répartir les 64 parts sur `[0 ; F(k_max)]` : variance exacte. L'énergie perdue se répartit sur toutes les ondes |
| 6 | Cette coupure réduit l'écart de w entre deux moyeux à 15,6 cm : 0,26·σw, contre 0,39·σw selon Dryden. Un tiers des secousses en roulis manque | Valeur approuvée gardée, écart écrit. L'étude de la tâche B7 donne aussi le résultat avec 0,25 m (0,33·σw), sans choisir seule |
| 7 | Composante perpendiculaire au trajet : « moins d'énergie aux basses fréquences ». Chiffré : corrélation de 0,37 à 10 m au lieu de 0,51, et de 0,06 à 20 m au lieu de 0,24 | Accepté, écrit dans la crate |
| 8 | Le champ avance à la vitesse du vent à 10 m. À 3 m, le vent moyen n'en vaut que 79 % : pour un drone immobile, la turbulence défile 26 % trop vite | Accepté : une vitesse selon la hauteur déchirerait le champ |
| 9 | Graine à la fois dans le scénario et dans `load_weather` | Celle de l'appel si elle est donnée, sinon celle du scénario. Le journal garde celle qui a servi |
| 10 | `load_weather(toml, graine)`, alors que le noyau et les extensions veulent un identifiant | `load_weather` prend un identifiant ; `set_weather` prend un texte, pour les essais et les futures créations locales |
| 11 | Entre `set_environment` et la météo, « le dernier appel l'emporte ». Le plan des extensions veut que `load_world` et `load_weather` se combinent | `set_environment` retire la météo. `load_world`, plus tard, se combinera avec elle |
| 12 | Le compteur **et** le déplacement X entrent dans le point de reprise | Compteur seul : X s'en déduit exactement en mode `fixed`. X viendra avec `timeline` |
| 13 | Le journal garde « la version de `weather` » | `PHYSICS_VERSION` la couvre déjà : un seul numéro |
| 14 | Hiver et Canicule ont une température, mais ni pression ni humidité, pourtant exigées ensemble | 101 325 Pa et 0,6 [supposé] |
| 15 | `shelter` se lit dans `setup.toml`, que le générateur n'écrit pas encore | Unreal donne 1 dans une maison fermée (`IsIndoors()`), 0 ailleurs |
| 16 | « Recommencer » remet le temps à zéro, mais cette demande n'existe pas | La même météo rechargée après `reset` repart de zéro. Les modes feront ces deux appels |

Limites voulues : colonnes d'air identiques à toute hauteur, hors intensité ; hauteur comptée depuis le départ, même sur un terrain en pente ; rafale plane, sans écart d'un côté à l'autre du drone ; aucun effet d'un mur ou d'un arbre.

## Points à surveiller
1. Zéro négatif : `v − (−0)` peut changer un signe, donc un bit. Par temps calme, rendre exactement `DVec3::ZERO`.
2. `Sim::environment()` lit aujourd'hui `inputs.wind[0]` : avec la météo, le journal noterait une rafale comme vent uniforme.
3. Une demande refusée parce que le drone vient d'être armé : l'affichage ne doit pas montrer un vent que le vol ne subit pas.
4. Un nouveau tirage au milieu du code décale tous les autres : l'ordre des tirages est fixé et contrôlé.
5. Aucun essai ne lance de mesure de temps au niveau rapide.

---

# Lot A : la crate `weather`

Dossier `rust/crates/weather`. Dépendances : `content-id`, `glam`, `rand_chacha`, `serde`, `toml`, toutes déjà dans l'espace de travail. Commande de chaque tâche, depuis `rust/` : `cargo nextest run -p weather`, résultat attendu : tout réussit. Chaque essai est d'abord vu en échec. Avant chaque commit : `scripts/verifier.sh`.

### Tâche A1 : scénario
Fichiers : `Cargo.toml`, `src/lib.rs`, `src/scenario.rs`, `tests/scenario.rs`.

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub id: String, pub seed: u64, pub turbulence_height_m: f64,
    pub sun: Sun,                    // elevation_deg, azimuth_deg
    pub wind_mps: f64, pub wind_from_deg: f64,
    pub gust_mps: f64, pub gust_interval_s: f64, pub gust_length_m: f64,
    pub turbulence: f64, pub roughness_m: f64,
    pub air: Option<AirSample>,      // temperature_c, pressure_pa, humidity
    pub visibility_m: f64, pub cloud_cover: f64,
}
impl Scenario {
    pub fn from_toml(text: &str) -> Result<Self, ScenarioError>;
    pub fn to_toml(&self) -> String;
}
pub enum ScenarioError {
    Syntax(String),                  // TOML illisible, champ inconnu ou absent
    Schema(u32),
    Later(&'static str),             // mode autre que `fixed`, ou plusieurs [[step]]
    Id(IdError),                     // règle de `content-id`
    Range(&'static str),             // nom du champ hors bornes ou non fini
    Gusts,                           // rafales impossibles, voir A4
    TooStrong,                       // rafale + 3 écarts types le long du vent, au sol ≥ 25 m/s
}
/// Vecteur du vent dans ENU : d'où il vient, depuis le nord, en degrés.
pub fn wind_vector(speed_mps: f64, from_deg: f64) -> DVec3;
```

- Format et bornes : section 5 de la conception. Un seul `[[step]]`, avec `t_s = 0`. `schema` est lu avant le reste. `id` : `content_id::check_part`. `seed` : de 0 à 2⁶³ − 1, limite d'un entier TOML. Directions : de 0 inclus à 360 exclu.
- `wind_vector = −vitesse·(sin a, cos a, 0)`.

Essais :
- [x] `every_field_survives_a_round_trip` : `from_toml(to_toml(s)) == s`, avec et sans air, et avec 0,1 + 0,2 dans un champ.
- [x] `wind_comes_from_where_it_says`, à 1e-12 : 3 m/s de 240° → (2,598076211353315 ; 1,5 ; 0) ; de 0° → (0 ; −3 ; 0) ; de 90° → (−3 ; 0 ; 0).
- [x] `each_bound_is_refused_by_name` : pour chaque champ, juste sous et juste au-dessus de ses bornes, puis NaN et infini, `Range` avec son nom ; les bornes exactes passent.
- [x] `traps_are_refused` : champ inconnu, `schema = 2`, `mode = "random"`, deux étapes, température sans pression, `id = "../x"`, texte vide. Aucune panique.
- [x] `too_strong_is_refused` : turbulence 1, z0 0,03 m, vent 13 et rafale 18,5 acceptés (pointe de 24,92 m/s) ; 18,6 refusée (25,02) ; vent 15 et rafale 20 refusés (27,41 m/s). **Limite en ville**, z0 = 1 m : 11 m/s sans rafale passent (24,70), 11 et 11,4 m/s sont refusés (25,10). La borne de 25 m/s n'est pas relevée pour l'éviter.
- [x] `a_huge_line_gives_a_short_error` : l'erreur garde 200 signes du texte fautif au plus.

Écarts : le refus des rafales est essayé ici (`accepted_and_refused_gusts`), et `dryden` est écrite dès cette tâche, car `TooStrong` en a besoin. Un identifiant mal écrit a sa variante, `Id`. La bibliothèque TOML accepte une graine au-delà de 2⁶³ − 1 : `Range("seed")` la refuse.

### Tâche A2 : vent moyen et air
Fichiers : `src/mean.rs`, `src/air.rs` ; essais dans chaque fichier.

```rust
/// U(z)/U10. Nul sous z0. Hauteur de 1 m au minimum.
pub(crate) fn profile(height_m: f64, roughness_m: f64) -> f64;
/// Densité en kg/m³, puis vitesse du son en m/s.
pub fn air(sample: &AirSample) -> (f64, f64);
```

`air` : `T = t + 273,15` ; formules de la section 6 de la conception.

- [x] `profile_values`, à 1e-12, z0 = 0,03 : 0,6036274030724842 à 1 m et en dessous ; 0,7927451938550316 à 3 m ; 0,9147977119112117 à 6,096 m ; exactement 1 à 10 m ; 1,1891177907825472 à 30 m. Avec z0 = 2 m : 0 à 1 m.
- [x] `air_values`, à 1e-9 en relatif, à 101 325 Pa :

| Température, humidité | ρ | Vitesse du son |
|---|---|---|
| 15 °C, 0 | 1,2250122659906946 | 340,29228686527705 |
| −10 °C, 0 | 1,3413919226495103 | 325,195465066781 |
| 35 °C, 0 | 1,1455047361519344 | 351,90373754764244 |
| 35 °C, 0,6 | 1,131112986659019 | 354,13539015957775 |

Ces valeurs, comme tous les « Prototype » de ce plan, viennent d’un calcul séparé, en Python. Elles contrôlent le code, pas la physique.

### Tâche A3 : champ turbulent
Fichier : `src/field.rs`.

```rust
/// Échelles Lu et Lw, en mètres. h borné de 10 à 1 000 pieds.
fn dryden(height_m: f64) -> (f64, f64);
/// Écarts types à cette hauteur : le long du vent, de travers, vertical.
pub(crate) fn spread(height_m: f64, friction_mps: f64) -> DVec3;
pub(crate) struct Waves { kx: [f64; 64], ky: [f64; 64], phase: [f64; 64], /* direction unitaire */ }
impl Waves { pub(crate) fn draw(scale_m: f64, rng: &mut ChaCha8Rng) -> Self; }
pub(crate) struct Field { horizontal: Waves, vertical: Waves }
impl Field {
    pub(crate) fn new(seed: u64, reference_height_m: f64) -> Self;
    /// Composantes d'écart type 1 : x, y, z. `at` : position dans le champ, donc déplacement retiré.
    pub(crate) fn unit(&self, at: DVec2) -> DVec3;
}
```

Règles fixes :
1. Générateur `ChaCha8Rng::seed_from_u64(seed)`. Un tirage `u = (next_u64() >> 11)·2⁻⁵³`. Ordre : famille horizontale puis verticale ; dans chacune, 64 parts, 1 angle commun, 63 échanges, 64 phases.
2. Onde n : `p = (n + u)/64·F(2π·L/0,5)`, `F = 1 − 1,5·s + 0,5·s³`. Trouver s par 60 dichotomies sur [0 ; 1] ; `k = √(1/s² − 1)/L`.
3. Directions : `θₙ = π·(n + u)/64`, u commun à la famille, puis mélange de Fisher-Yates (i de 63 à 1, j = ⌊u·(i + 1)⌋). Sur π et non 2π : deux ondes opposées seraient sur le même axe.
4. Horizontale : amplitude `2/√64`, direction (−sin θ, cos θ). Verticale : amplitude `√(2/64)`. Phase : `2π·u`.
5. Vent turbulent : `turbulence·spread(z, u*)`, dans les axes du vent et non ceux du monde. Le long et de travers n'ayant plus la même intensité, le vent final n'est plus sans divergence.

- [x] `dryden_values`, à 1e-9 en relatif : à 3 m, 23,05480061160221 m et 3,048 m ; à 10 m, 67,365951224315 m et 10 m ; à 400 m, mêmes valeurs qu'à 304,8 m.
- [x] `variance_matches` : 100 graines, 1 000 positions tirées dans un carré de 10 km. Moyenne des variances de chaque axe à 5 % de 1. Prototype : 0,989 à 0,999, erreur type 0,4 %.
- [x] `coherence_along_the_wind` : 100 graines, corrélation moyenne entre deux points séparés le long de x, à 0,05 près. u : `e^(−r/Lu)` à 1, 5 et 20 m, soit 0,958, 0,805 et 0,420. w : `e^(−r/Lw)·(1 − r/(2Lw))` à 1, 5 et 10 m, soit 0,602, 0,035 et −0,024. Tolérance : écart dû à la coupure (0,025 au plus) et trois erreurs types (0,024).
- [x] `spectrum_by_octave` : part de variance entre 0,25, 0,5, 1, 2, 4 et 8 fois 1/L, moyenne sur 400 graines, calculée depuis la liste des ondes. À 10 % de la théorie, seuil de la conception. u, cumul `(2/π)·atan x` : 0,139, 0,205, 0,205, 0,139 et 0,077. w, cumul `(2·atan x − x/(1 + x²))/π` : 0,087, 0,173, 0,237, 0,192 et 0,113. Prototype : 5 % d'écart au plus.
- [x] `neighbours_differ_a_little` : écart efficace de w entre deux points à 15,6 cm, sur 100 graines : 0,259·σw à 10 % près. Ce n'est pas la valeur de Dryden : voir le constat 6.
- [x] `same_seed_same_bits` : deux champs de même graine, bits égaux ; graine suivante, vent différent.
- [x] Vérifié en cassant la règle : F remplacé par `1 − s`, puis mélange retiré. Trois essais statistiques échouent à chaque fois. Directions sur 2π au lieu de π : seul `golden_wind` le voit, car les moyennes ne changent pas.

### Tâche A4 : rafales
Fichier : `src/gust.rs`.

```rust
pub(crate) struct Gusts { seed: u64, spacing_m: f64, length_m: f64 }
impl Gusts {
    /// De 0 à 1, à l'abscisse `s` du champ, le long du vent.
    pub(crate) fn shape(&self, s: f64) -> f64;
}
```

- `spacing_m = wind_mps·gust_interval_s`. Une rafale par case `c = ⌊s/spacing⌋`, qui commence à `r·(spacing − length)`, avec `r = (splitmix64(seed ^ c as u64) >> 11)·2⁻⁵³`. Jamais deux rafales superposées, espacement moyen exact, calcul direct à toute abscisse, sans état.
- La graine est mélangée une première fois par `splitmix64` : sinon, deux graines voisines auraient les mêmes rafales, dans d'autres cases (`neighbour_seeds_have_their_own_gusts`).
- `splitmix64` : 5 lignes, algorithme public. Relancer ChaCha à chaque point coûterait plus.
- Force : `(gust_mps − wind_mps)·profile(z)`, dans le sens du vent.
- Aucune rafale si `gust_mps == wind_mps`. Refus `Gusts` : `gust_mps < wind_mps` ; `wind_mps < 1` avec une rafale ; `spacing_m < 1,5·length_m`.

- [x] `splitmix_reference` : `splitmix64(0) = 0xe220a8397b1dcdaf`.
- [x] `gusts_never_overlap_and_never_jump` : de −50 à +50 km, pas de 1 cm, espacement 140 m, longueur 40 m. Forme de 0 à 1 ; écart entre deux pas sous `π·0,01/40` ; une seule rafale par case, y compris à gauche de zéro.
- [x] `average_wind_includes_gusts` : moyenne de la forme sur 100 km égale à 40/(2·140) = 0,142857, à 0,5 % près.
- [x] `accepted_and_refused` : 1 m/s, 60 s et 40 m acceptés (cas exact de Brume) ; 1 m/s, 59 s et 40 m refusés.

### Tâche A5 : assemblage
Fichiers : `src/lib.rs`, `tests/weather.rs`, `tests/no_alloc.rs`.

```rust
/// Vent météo le plus fort, en m/s.
pub const MAX_WIND_MPS: f64 = 25.0;
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub scenario: Scenario,
    pub seed: u64,
    pub shelter: f64,        // 0 ouvert, 1 fermé
    pub ground_z_m: f64,     // altitude du départ
}
/// Ne change jamais pendant le vol : le temps est donné à chaque appel.
pub struct Weather { /* privé */ }
impl Weather {
    pub fn new(setup: Setup) -> Result<Self, ScenarioError>;   // `shelter` ou altitude impossible : Range
    pub fn setup(&self) -> &Setup;
    pub fn is_calm(&self) -> bool;
    /// `steps` : pas de 1 ms de temps météo.
    pub fn wind(&self, steps: u64, at: DVec3) -> DVec3;
    pub fn air(&self) -> Option<(f64, f64)>;
}
```

`wind` : `z = max(at.z − ground_z_m, 1)` ; position dans le champ `at.xy − U10·steps·0,001` ; somme du vent moyen, de la rafale et de la turbulence, multipliée par `1 − shelter` ; si la norme dépasse 25 m/s, le vecteur est ramené à 25 sans changer de direction. `is_calm` si `wind_mps` et `gust_mps` sont nuls, ou si `shelter` vaut 1 : `wind` rend alors `DVec3::ZERO` avant tout calcul.

Écart avec l'exemple du contrat, où `step` avance le temps : ici, le vent est une fonction pure et le compteur appartient à `Sim`. Le vol et l'affichage lisent ainsi le même objet, sans copie ni verrou.

- [x] `calm_is_exactly_zero` : bits de `DVec3::ZERO` pour un scénario calme, et pour `shelter = 1` avec 10 m/s.
- [x] `never_above_25` : vent 13, rafale 18, `turbulence = 1`, 100 graines, 1 000 positions et instants, hauteurs de 0 à 500 m. Norme de 25 + 1e-9 au plus, jamais NaN. La borne est atteinte au moins une fois.
- [x] `field_moves_with_the_wind` : sans rafale, à 10 m : `wind(t, p)` égale `wind(0, p − U·t)` à 1e-9 près, après 10 min puis 10 h.
- [x] `hubs_stay_coherent_after_ten_minutes` : écart efficace entre deux moyeux sur la minute 10 égal à celui de la minute 0, à 15 % près, moyenne de 100 graines.
- [x] `smooth_from_step_to_step` : à 6 m/s de vent, drone immobile, deux pas voisins diffèrent de 0,05 m/s au plus. Prototype : 0,027 m/s.
- [x] `golden_wind` : 5 valeurs écrites, pour `venteux` et la graine 48213, à 1e-9 en relatif. L'échec dit d'augmenter `PHYSICS_VERSION`.
- [x] `wind_allocates_nothing` : compteur d'allocations, comme `drone-runtime/tests/no_alloc.rs`.

Ajouts : `a_gust_adds_its_strength_along_the_wind` (6 puis 9 m/s à 10 m, 79 % de ces valeurs à 3 m), `shelter_and_start_height`, `many_seeds_give_the_expected_mean_and_spread` (vent oblique de 240°, à 3 et 300 m ; à 3 m, 4,76 m/s, écarts types de 0,985, 0,792 et 0,516 m/s, à 5 % ; aucun lien entre les axes). `Weather::new` refuse aussi un scénario impossible construit sans passer par un texte. A3, A4 et A5 vont dans un seul commit : seules, les deux premières seraient du code inutilisé.

25 règles cassées une par une sur la première version. **L'affirmation d'origine était fausse** : elle disait que seules les directions sur 2π n'étaient vues que par `golden_wind`. La relecture a trouvé d'autres cas : rafale sans profil de hauteur, intensité prise à hauteur fixe, mêmes tirages pour u et w. Essais complétés. 11 règles cassées sur la seconde version, dont ces trois et les axes du monde au lieu de ceux du vent : toutes vues. Parmi ces 11, seules les directions sur 2π ne sont vues que par `golden_wind`.

Position NaN ou infinie : `wind` rend un vent NaN. C'est écrit dans la crate ; le refus revient à l'appelant (B1, B4).

### Tâche A6 : comparaison à du vent réel
Fichiers : `examples/comparer.rs` et `docs/etudes/2026-12-27-meteo-turbulence.md`. Les données restent hors du dépôt ; adresse, taille et empreinte sont écrites dans l'étude.

**Règle écrite et enregistrée dans un commit séparé, avant de télécharger :**

| | Source principale [7] | Source de secours et de recoupement [8] |
|---|---|---|
| Mesure | Variances et covariances sur 100 s, à 2,5 et 5,3 m, terrain agricole plat | σu/u*, σv/u* et σw/u* selon la stabilité et la hauteur |
| Tri | Air presque neutre : `abs(z/L) < 0,05` ; vent de 2 à 8 m/s à 2,5 m | Air presque neutre ; terrains plats ; moins de 10 m de haut |
| Comparé | Médianes de σu/U, σv/U et σw/U, chaque hauteur | Médianes des trois rapports |
| Côté modèle (première version) | Même durée de 100 s, même vent, z0 tiré du profil entre les deux hauteurs | `σw/u* = 0,25·ln(6,096/z0)`, soit 1,33 pour 0,03 m ; σu/u* = 2,61 à 3 m |
| Verdict | « Proche » si l'écart est de 25 % au plus [supposé], sinon « écart » | Idem |

- [x] Lire d'abord le dictionnaire de données de [7]. S'il manque le vent moyen ou une covariance, le dire et n'utiliser que [8]. Ne rien deviner.
- [x] Repère avant mesure, sans la perte due aux 100 s : à 2,5 m et z0 = 0,03 m, le modèle donne σw/U = 0,120 et σu/U = 0,236.
- [x] L'étude donne tous les écarts, même mauvais. Aucune valeur n'est changée ici. Un écart de plus de 25 % est rapporté avec une proposition.

**Seconde version**, constantes d'air neutre : 5 écarts sur 6 sous 25 % chez Purdue, le dernier à +26 % ; Zenodo tout juste sous 25 %, mais moins bon qu'avant le long du vent et de travers. Voie choisie après avoir vu ces données : **elles ne la valident pas**, il en faudra de neuves.

**Première version** : source principale, un seul écart sur six sous 25 % ; le modèle est trop fort de 19 à 71 %. Source de recoupement : les trois rapports sous 25 %, sur chaque site. Précisions ajoutées à la règle après lecture des données : voir l'étude.

### Tâche A7 : coût, fin du lot
Fichier : `examples/cout.rs`. 100 000 pas de cinq points, `venteux`, drone à 20 m/s ; médiane, p99 et maximum. `cout budget` échoue si le p99 atteint 10 µs, ou s'il n'est pas un nombre.
- [x] Mesure par `scripts/mesurer.sh`, **seulement quand aucun autre agent ne mesure ni ne compile**. « NON MESURABLE » n'est pas une réussite. Résultat du 27/12/2026 : médiane 4,7 µs, p99 5,4 µs, maximum 32,9 µs ; 0,3 cœur pris par d'autres programmes. Seconde version, deux exponentielles de plus par point : médiane 4,7 µs, p99 7,0 µs, maximum 115,7 µs ; 0,1 cœur pris ailleurs.
- [ ] `scripts/verifier.sh complet`, relecture indépendante, demande de fusion. Le jeu ne change pas encore.

## Budget de temps
| Part, p99 par pas de 1 ms | Valeur |
|---|---|
| Budget du noyau en vol, vent compris | 60 µs |
| Physique sans météo | 2 à 5 µs aujourd'hui |
| **Permis à la météo** | **10 µs**, seuil de la conception |
| Attendu | Environ 5 µs : 4,7 µs mesurés sur le prototype de la conception, 640 cosinus |

Si la mesure dépasse 10 µs : remplacer `cos` par un polynôme sur les tableaux d'ondes, avant toute publication, car les bits changent. Ne pas passer à « une valeur et un gradient » : pour l'onde la plus courte, la phase tourne de 2,8 rad entre deux moyeux opposés, donc un gradient est faux.

---

# Lot B : branchement

### Tâche B0 : revérifier après les fusions
Attendre dans `main` : `cadence-betaflight` (session et boucle), puis `extensions-base` jusqu'à l'API C version 7 et Unreal.
- [x] Fait le 27/12/2026, sur `main` 6fee5cc. Écarts avec ce plan, qui passent avant le texte ci-dessous :
  - l'API C vaut 8 (menus) : la météo prend la **9** ; l'ancienne refusée par `essai.c` est la 8 ;
  - journal : 24 est pris par les dégâts réalistes. `WEATHER = 25`, sans `FIRST_WEATHER` : au début d'un rejeu, le drone n'est jamais armé, la demande ordinaire suffit ;
  - `SimConfig` ne reçoit **aucun champ** : la météo se donne par `Sim::set_weather` ou `Session::start_in`. Les nombreux `SimConfig { … }` des autres branches restent valables ;
  - `Snapshot` publie avec chaque pose le numéro de la météo et son temps ;
  - `set_environment` retire la météo, aussi avant le départ : la donner après ;
  - une position non finie ne demande aucun vent (`Sim::blow`), et `sample_wind` la refuse.
- [x] États finaux de `drone-core/tests/version.rs` et `drone-runtime/tests/version.rs` : inchangés. Empreinte des pas du journal d'essai, relevée avant la tâche puis après : `65791d24…`, 116 469 octets, identique.
- [x] Point de reprise : un seul mot de plus, et seulement avec une météo. La branche des dégâts ajoute les siens avant.

### Tâche B1 : `Sim`
Fichiers : `rust/Cargo.toml`, `drone-runtime/{Cargo.toml, src/sim.rs, src/lib.rs, tests/weather.rs}`, `drone-core/src/lib.rs`, et `weather: None` partout où `SimConfig` est écrit (`git grep -n 'SimConfig {'`).

```rust
pub struct SimConfig { /* … */ pub weather: Option<Arc<Weather>> }
pub enum SimCommand { /* … */
    /// Remplace la météo et remet son temps à zéro. `None` : retour au vent uniforme.
    /// Ignoré si le drone est armé.
    Weather(Option<Arc<Weather>>),
}
impl Sim {
    pub fn set_weather(&mut self, w: Option<Arc<Weather>>) -> Result<(), EnvironmentRefused>;
    pub fn weather(&self) -> Option<&Arc<Weather>>;
    pub fn weather_steps(&self) -> u64;
}
```

- `Sim` garde `base: (Environment, DVec3)`, soit le milieu et le vent uniforme demandés. `environment()` rend `base`.
- Air : si `weather.air()` existe **et** si `base.0 == Environment::default()`, ρ et vitesse du son viennent de la météo. Sinon, ceux de `base`, sans formule.
- `set_environment` remplace `base` et retire la météo.
- Dans `simulate`, avant les sous-pas : si une météo existe, `inputs.wind[i] = w.wind(steps, position + attitude·rᵢ)`, avec les quatre moyeux puis `cop_m`. Vent constant pendant les 4 sous-pas. Place fixe et commentée.
- Position non finie : ne pas appeler `wind`. Le noyau arrête déjà un vol dont l'état n'est plus fini ; vérifier que cet arrêt passe avant, sinon refuser ici.
- `weather_steps` avance de 1 par pas calculé en phase `Flying`, et seulement là. Pause, gel, démarrage et réapparition le laissent en place. `reset` aussi.
- `visit` : `weather_steps` en **dernier**, seulement si une météo existe. Sans elle, les 256 mots ne changent pas.
- `PHYSICS_VERSION` passe à `1.1.0` : ajout neutre par défaut.

Essais :
- [x] `no_weather_changes_nothing` : `version.rs` réussit sans toucher ses valeurs ; `checkpoint()` identique mot à mot à celui noté avant la tâche.
- [x] `calm_weather_flies_like_none` : même vol de 10 s avec chocs, avec `calme` et sans météo : `State` égaux au bit près.
- [x] `each_hub_gets_the_wind_at_its_place` : drone incliné de 40° et tourné ; chaque vent égale `Weather::wind` calculé à part à la position du moyeu. Au moins deux moyeux diffèrent de 1 cm/s.
- [x] `drag_follows_the_formula` : ni gravité, ni turbulence, ni rafale, rotors arrêtés, départ à 10 m, vent de 6 m/s selon x. Écart entre le vent et la vitesse du drone égal à `U/(1 + ρ·CdA·U·t/(2m))`, à 0,1 % après 5 s (seuil de la conception).
- [x] `weather_time_only_runs_in_flight` : pause de 1 s, gel de 1 s et réapparition ; compteur égal au nombre de pas en `Flying` ; aucun saut de vent à la reprise.
- [x] `armed_refusal`, `uniform_wind_comes_back` (après `Weather(None)`), `cold_air_needs_more_rotor_speed` : le régime de stationnaire suit 1/√ρ entre 35 °C et −10 °C, à 1 % près.
- [x] `no_alloc.rs` : vol avec `venteux`, aucune allocation.

### Tâche B2 : journal et rejeu
Fichiers : `drone-runtime/src/journal.rs`, `tests/journal.rs`.
- Demandes : `WEATHER = 24` et `FIRST_WEATHER = 25`, ce dernier juste après `FIRST_ENVIRONMENT`, seulement si une météo existe. Contenu : longueur, puis JSON `{ "seed" en texte, "shelter", "ground_z_m", "scenario" : TOML complet }`, ou `null` pour `Weather(None)`. Jamais les cinq vents.
- `MAGIC` ne change pas : un journal sans météo garde les mêmes octets, et les anciens se lisent toujours.
- Météo illisible au rejeu : `Err(ReplayError::OtherVersion)`, jamais une fin de journal silencieuse.

- [x] `a_windy_flight_replays_bit_for_bit` : le vol agité actuel, plus `rafales`, un changement de météo désarmé et un enregistrement commencé en vol.
- [x] `a_flight_without_weather_writes_the_same_bytes` : empreinte du fichier égale à celle notée avant la tâche. `an_old_journal_still_replays` (`tests/frozen.rs`) : journal écrit par le code d'avant la météo, a68b8fb.
- [x] `a_forged_weather_is_refused` : vent de 300 m/s, scénario coupé, `shelter = 2`. Refus, sans panique.
- [x] Rejeu identique quel que soit l'affichage. Écart : pas d'essai à 30, 60 et 144 images/s. Les vols de 30 s sont lus 200 fois par seconde, leur rejeu ne l'est jamais, et tous deux sont égaux au bit près.

### Tâche B3 : contenu
Fichiers : `drone-runtime/src/catalog.rs` et `tests/catalog.rs`, `extensions/etherfpv.base/data/weather/<id>.toml`, `extension.toml`.
- `KINDS` reçoit `"weather"` ; `pub fn weather(&self, id: &ContentId) -> Result<Scenario, CatalogError>` contrôle que l'`id` intérieur est celui du manifeste. Sceller par `drone-headless contenu extensions/etherfpv.base --sceller --origine "création etherFPV"`.
- Commun [supposé] : vent de 240°, z0 0,03 m, turbulence 1, référence 3 m, graine 48213, rafale de 40 m.

| `id` | Titres fr, en | Vent / rafale | Intervalle | Autre |
|---|---|---|---|---|
| `calme` | Calme, Calm | 0 / 0 | sans effet | visibilité 20 km |
| `brise` | Brise, Breeze | 3 / 5 | 20 s | 20 km |
| `venteux` | Venteux, Windy | 6 / 9 | 20 s | 20 km |
| `rafales` | Rafales, Gusty | 7 / 13 | 20 s | 20 km |
| `brume` | Brume, Mist | 1 / 2 | 60 s | 1,5 km |
| `hiver` | Hiver, Winter | 3 / 5 | 20 s | −5 °C, 101 325 Pa, 0,6 |
| `canicule` | Canicule, Heatwave | 2 / 4 | 30 s | 35 °C, 101 325 Pa, 0,6 |

- [x] `base_is_intact` : liste précédente plus ces sept contenus. Tous s'ouvrent et font une `Weather`. Les empreintes des drones et des cartes ne bougent pas.
- [x] Identifiant intérieur faux : `Content`. Météo demandée comme drone : `NotFound`.

### Tâche B4 : session et API C, version 8
Fichiers : `drone-runtime/src/{session.rs, pose.rs}`, `drone-cabi/src/{lib.rs, session.rs, types.rs}`, `include/drone_sim.h`, `tests/essai.c`.

```c
/* seed NULL : graine du scénario. shelter : 0 ouvert, 1 fermé. Avant start, ou drone désarmé. */
int32_t (*load_weather)(DsSession *s, const DsCatalog *c, const char *id, const uint64_t *seed, double shelter);
int32_t (*set_weather)(DsSession *s, const uint8_t *toml, uintptr_t len, const uint64_t *seed, double shelter);
int32_t (*get_weather)(DsSession *s, DsWeather *out);
/* points et winds : 3·count nombres, ENU, m et m/s. count ≤ 256. Même retard que sample. */
int32_t (*sample_wind)(DsSession *s, const double *points, uint32_t count, double delay_s, double *winds);
typedef struct DsWeather {           /* 96 octets */
  uint64_t seed;
  double wind_mps, wind_from_deg, gust_mps;   /* à 10 m, abri compris ; vent hors rafale */
  double rho, sound_speed;
  double sun_elevation_deg, sun_azimuth_deg, visibility_m, cloud_cover, turbulence, shelter;
} DsWeather;
```

- `DsSeatState` reçoit `weather_time_s` à la fin : 232 octets au lieu de 224.
- L'altitude du départ vient du parcours. La météo est construite dans le thread du jeu, puis donnée à la boucle par `Arc`.
- Chaque météo porte un numéro. `PoseSample` publie le numéro et le compteur : le jeu garde la météo en vigueur et celle en attente, et `sample_wind` utilise celle de la pose lue. Une demande arrivée trop tard, refusée par la boucle, ne s'affiche donc jamais. Elle donne un événement de refus.
- L'ancienne `Weather` est libérée par le thread du jeu, pas par la boucle.

- [x] `essai.c` : tailles, `ds_get_api(7)` rend NULL, identifiant absent ou d'un autre genre refusé en le citant, et la météo précédente reste ; refus drone armé ; `count = 257`, `shelter = 2` et un point NaN ou infini refusés.
- [x] `the_shown_wind_is_the_felt_wind` : vent rendu à la position d'un moyeu, au même pas : égal au bit près à celui du pas suivant (la conception demandait 1 cm/s).
- [x] Avec le vrai Betaflight : stationnaire de 30 s dans `venteux`, puis rejeu exact. Fait par `drone-headless meteo`, lancé par `scripts/vols.sh`. Écart au plus : 1,33 m, limite de 3 m [supposé].

### Tâche B5 : Unreal, image et son
Fichiers nouveaux : `Plugins/DroneSim/Source/DroneSim/Private/{DroneWeather.h, DroneWeather.cpp}`. Modifiés : `DronePawn.cpp` (soleil, ciel), `DroneSound.{h,cpp}`, `DroneSimSubsystem.cpp`, `DroneSimTests.cpp`, `scripts/unreal.sh`.
- `-DroneMeteo=<id>` et `-DroneGraine=<n>`. Sans option : `calme`. `shelter` vaut 1 si `IsIndoors()`, 0 sinon.
- Soleil depuis `get_weather` ; sans option, garder l'angle actuel : les images d'essai ne changent pas. Brume : `Exponential Height Fog` réglé par la visibilité, sans volume. Pas de nuages volumétriques.
- Une manche à air et des drapeaux près du départ, dessinés par le code, sans collision, orientés par `sample_wind`. Position : 5 m du départ, hors du parcours [supposé]. Le retard de la toile est un simple effet d'image [supposé].
- Son : souffle selon `‖vitesse − vent‖`, volume séparé, nul sous 3 m/s [supposé]. Écran prêt : « vent 6 m/s de l'ouest-sud-ouest, rafales vers 9 ».

- [x] `DroneSim.Meteo` : la manche à air pointe où va le vent, pour quatre directions : le repère d'Unreal est une réflexion. Écart de 1° au plus.
- [x] `scripts/unreal.sh essai-meteo` : vol automatique avec `rafales`, portique passé, image et son produits. `essai`, `essai-petit`, `essai-carte` et `essai-interieur` comme avant.
- [x] Coupe séparée : `DroneSim.Brume`, `DroneSim.Reperes`, `DroneSim.SonDuVent`.
- [x] (carte graphique : 5,34 à 5,39 ms avec `brume`, 5,24 à 5,25 ms avec `calme`, en médiane ; image de 5,8 ms) `rendu` avec `brume`, 1080p, machine calme : 60 images/s, 1,5 ms de carte graphique en plus au maximum (conception).

Limite : les textes en vol sont seulement en français, comme le reste de l'affichage de vol. Le vent est annoncé « supposé ».

Écarts : sans option, **aucune** météo au lieu de `calme` ; le vent annoncé, les repères et la brume se posent avant le vol. `essai-meteo` vole deux tours complets, `rafales` et `brume`, avec dix portiques et sans choc.

**Soleil et nuages facultatifs** (27/12/2026, avant publication du catalogue) : `[sun]` et `cloud_cover` peuvent manquer, et les sept météos ne les écrivent plus. Le jeu garde alors le soleil et le ciel de la carte ; le soleil écrit par la météo gagne. **Le jeu ne lit pas encore `cloud_cover`** : écrit, il ne change rien à l'image. `DsWeather` le dit par `has_sun` et `has_cloud_cover`, et passe à 104 octets. Aucun effet sur le vol : `sun_and_clouds_never_change_the_flight`.

**Réunion avec les dégâts réalistes** (27/12/2026) : le point de reprise passe de 256 à 320 mots, `weather_steps` après l'usure du drone, toujours écrit. Un point de 256 mots se relit : les mots absents valent zéro. La version du journal reste 2 ; un ancien jeu dit « illisible » devant un nouveau journal. Essais : `a_shorter_checkpoint_still_restores_a_broken_drone`, `a_broken_drone_in_a_gust_survives_every_checkpoint`, `the_wind_never_gives_energy_seen_from_the_air`, `a_lost_propeller_in_a_gale_stays_finite`. `PHYSICS_VERSION` : un seul passage à 1.1.0 pour les deux.

### Tâche B6 : menu
Fichiers : `DroneUiBackend.h`, `DroneUiFakeBackend.*`, `DroneUiModel.cpp`, `Resources/Textes/{fr,en}.json`, `DroneUiModelTests.cpp`.
- `virtual const TArray<FDroneUiWeather>& Weathers() const = 0;` avec `{ FString Id; FString Name; double Wind; double Gust; bool bRanked; }`. La ligne « Météo » lit cette liste au lieu du seul texte « Calme ».
- Autre que `calme` : « record personnel seulement ». Mention permanente : « turbulence : constantes publiées, non calée ».
- La liaison des menus au vrai jeu suit le plan de l'interface ; elle enregistrera l'identifiant, pas le rang.
- [x] Sept choix, dans l'ordre du catalogue ; liste vide supportée ; textes français et anglais complets ; verdict non classé pour `brise`.

### Tâche B7 : comparaison en vol, coût, fin
Fichiers : `drone-headless/src/hover.rs` ou un exemple voisin, `docs/etudes/2026-12-27-meteo-vol.md`.

**Règle écrite avant la mesure.** Source [6] : quadrimoteur de 0,65 kg, châssis QAV250. En stationnaire, `m·g·sin θ = ½·ρ·CdA·V²`, `CdA = 0,03 − 0,047·θ`, θ > 0 en radians, ρ = 1,2. **Signe corrigé avant toute mesure** : la première version du plan mettait un plus. La courbe de la figure 4 passe vers 6 m/s à 5°, 10,5 m/s à 12° et 12,4 m/s à 15° ; le moins donne 6,0, 10,5 et 12,4, le plus donne 5,2, 7,5 et 8,1. Précision des auteurs : 0,25 m/s.

| Vent | Inclinaison d'après [6] |
|---|---|
| 4 m/s | 2,4° |
| 6 m/s | 5,0° |
| 8 m/s | 8,1° |

- [x] (`docs/etudes/2026-12-27-meteo-vol.md` : écart sur les six lignes, non tranché : une autre source publiée donne plus que nous) Stationnaire de `5inch-6s` (0,70 kg) et de `reference-5inch-6s` dans un vent uniforme de 4, 6 et 8 m/s. Traduire l'inclinaison en vent par la formule. « Proche » si l'écart est de 25 % au plus [supposé]. Ce sont d'autres drones : c'est un repère, pas un calage, et la traînée de nos fiches ne change pas ici.
- [x] Repères de la conception : dérive en 5 s, manches lâchés, en Acro : 4 à 8 m à 3 m/s, 8 à 17 m à 6 m/s. Vitesses de rotation en stationnaire dans `venteux` : plus de 20 °/s est signalé comme sans doute exagéré.
- [x] Le même stationnaire avec une onde minimale de 0,5 puis 0,25 m : écart écrit (constat 6).
- [ ] `verifier.sh complet` : mesure `cout budget` de `weather` ajoutée, p99 sous 10 µs ; pas complet avec `venteux` sous 60 µs ; cadence avec Betaflight inchangée.
- [ ] Relecture indépendante, demande de fusion.

---

## Module de vol : les sept points
| Point | Où |
|---|---|
| Absent, il ne change rien | B1, `no_weather_changes_nothing` |
| Place fixe | B1, début de `simulate` |
| État dans `visit` | B1, `weather_steps` |
| Demandes par `SimCommand` | B1, `Weather` |
| Journal complet | B2, scénario, graine, abri, altitude |
| Ni fichier ni catalogue en vol | B4, construite avant d'entrer dans la boucle |
| Fin de session | B4, `Arc` libéré avec elle |

## Ce que sentira le pilote
- **Brise** : le drone glisse lentement ; il faut l'incliner un peu pour tenir sa place.
- **Venteux** : vent de 4,8 m/s à hauteur de portique, avec des écarts typiques de 1,0 m/s le long du vent et 0,8 m/s de travers. Nez dans le vent, il faut plus de gaz ; vent dans le dos, les virages s'élargissent. Les hélices voisines reçoivent un air un peu différent, environ 0,13 m/s de vent vertical : de petites secousses, que Betaflight corrige.
- **Rafales** : une poussée qui monte puis retombe en 6 s environ, sans mur invisible.
- **Près du sol**, moins de vent ; plus haut, davantage. **Hiver** : air 7 % plus dense, le drone porte mieux. **Canicule** : 8 % de moins, il faut plus de gaz.
- Derrière un mur ou un arbre, **aucun abri** : c'est la livraison 2, et l'écran le dit.

## Non calé à la fin de cette étape
- Écart de vent entre hélices, et turbulence sous 3 m : aucune donnée trouvée.
- Rafales : forme publiée, mais longueur, fréquence et force supposées.
- Turbulence : constantes publiées, jamais comparées à des données neuves. Hors domaine en forêt, sous les toits, par forte chaleur ou de nuit.
- Dérive : elle dépend de la traînée des fiches, elle-même supposée.
- Secousses en rotation : aucun vol réel dans un vent mesuré à cette échelle. Neural-Fly est réservé à un usage personnel et éducatif : ni intégré, ni utilisé comme critère.

## Repoussé
| Sujet | Vers |
|---|---|
| Vent autour des obstacles, `wind.bin`, sillages | Livraison 2 |
| Modes `timeline` et `random`, plusieurs `[[step]]` | Livraison 2 |
| Batterie froide | Livraison 2, et 1 partout sans source |
| Classement par préréglage, avertissement « jouable » | Livraison 2 |
| Pluie, neige, gouttes, nuit | Livraison 3 |
| Curseurs « Avancé », choix de la graine à l'écran | Après la liaison des menus. **Écart avec la livraison 1 de la conception** ; `set_weather` les attend déjà |
| `shelter`, météo par défaut d'une carte, `weather_set` | Étape 6 du générateur |
| Mondes | Plan des mondes : `load_world` fournira `base` |

**Propwash** : sujet séparé, dans le noyau. Il se raccordera dans `drone-core/src/step.rs`, là où `hub[i]` donne la vitesse de l'air à chaque moyeu, vent déjà retiré, avant l'appel à `loads`. Il ne passera jamais par `Weather::wind` : ses fluctuations viennent du souffle de l'hélice, pas du temps qu'il fait. Aucun code ici.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| `Weather` ne change pas ; le compteur est dans `Sim` | Un seul objet pour le vol et l'affichage, un seul mot à sauvegarder | Une signature et `visit` |
| Énergie des ondes courtes répartie sur les autres | Variance exacte ; 4 % de trop sur chaque octave de w, dans la tolérance | Une ligne ; bits et version changent |
| `cos` du système | Même garantie que le noyau, coût déjà mesuré | Un polynôme de 15 lignes environ, avant publication |
| Rafales par cases et `splitmix64` | Accès direct à toute abscisse, sans état | Une fonction |
| `PHYSICS_VERSION` seule, passage à 1.1.0 | Un numéro de moins à comparer ; un vol sans météo ne change pas | Un champ dans le journal |
| Une météo change seulement drone désarmé | Règle approuvée, déjà celle de `set_environment` | Une condition |
| Air de la météo seulement sur le milieu par défaut | Il n'existe pas encore d'identifiant de monde | Une condition, reprise par le plan des mondes |
| Comparaisons à 25 % | Aucun seuil publié ; fixé avant de voir les données | Le verdict change, pas le vol |
| Lot A fusionné seul | Aucun conflit, aucun effet sur le jeu | Une crate inutilisée quelques jours |

## Questions pour l'utilisateur
Aucune. Les seize constats ont chacun un choix par défaut, réversible et écrit ci-dessus.
