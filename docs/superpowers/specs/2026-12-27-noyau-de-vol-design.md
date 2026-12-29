# Noyau de vol du simulateur de drones FPV : conception

Date : 27/12/2026. État : **approuvé le 27/12/2026**, après dix audits. Seul l'essai jetable de l'étape 0 est écrit.

Légende : **[Décidé]** par l'utilisateur ; **[Proposé]** choix du concepteur, corrigeable ; **[Mesuré]** vérifié avec le vrai firmware ; **[À caler]** ordre de grandeur non validé.

## 1. Intention

Simuler le vol d'un quadrimoteur FPV piloté par le vrai firmware Betaflight, affiché dans Unreal Engine 5.9, avec une physique écrite en Rust.

- [Décidé] Unreal 5.9, Betaflight, Rust en dernière version stable, quadrimoteurs, décor visé : Paris le plus réaliste possible.
- [Décidé] Approche A : bibliothèque Rust et plugin C++ mince.
- [Proposé] But supposé : un pilotage crédible, proche d'un vrai drone, sans fermer la porte à une distribution.

### Découpage en projets

1. **Noyau de vol** : ce document. Physique, Betaflight, radio, pont Unreal, terrain de test.
2. **Cartes** : générateur séparé, dont Paris pourra devenir un contenu. Seul le contrat de collision (section 8) est fixé ici.
3. **Atelier, météo, mondes** : documents séparés. Ce noyau prévoit leurs paramètres dès l'étape 1, avec les valeurs de la Terre par temps calme.
4. **Jeu** : modes, multijoueur, extensions, formation. Documents séparés.

Tout le code est dans un seul dépôt.

## 2. Objectifs et limites

**Objectifs de la V1**
- Un drone 5 pouces 6S, piloté en Acro et en Angle avec une radio USB, dans un terrain de test Unreal.
- Physique à cadence fixe, insensible au nombre d'images par seconde.
- Collisions fiables jusqu'à 50 m/s contre un décor fixe.
- Réglage du drone par Betaflight Configurator.
- Tout le noyau testable sans Unreal.

**Hors V1** : plusieurs drones, propwash (première priorité de la V2), vortex ring state, effet de sol, conduits d'hélice, vent et rafales (mais leurs entrées existent, à zéro), ralenti, vibrations, objets mobiles, casse, vue de poursuite, Windows, multijoueur, décor de Paris, **distribution du jeu** (une bibliothèque compilée ici dépend de la glibc de NixOS et ne fonctionne pas ailleurs).

**À éviter absolument**
- Lier du code GPL (Betaflight, SimITL) au jeu, ou en recopier.
- Une physique qui change avec la fluidité de l'affichage.
- Présenter comme réalistes des paramètres non calés sur un vrai drone.

## 3. Contraintes

- Machine de développement : Linux NixOS, processeur portable à 24 threads, circuit graphique intégré (Radeon 890M). UE 5.9.0 précompilé. [Mesuré] L'éditeur démarre et son serveur MCP répond, avec NSS et NSPR ajoutés à `steam-run` par `scripts/editor.sh`.
- Betaflight SITL 2026.12.2, non modifié, compilé avec `make TARGET=SITL`. [Mesuré] La compilation fonctionne sur cette machine avec gcc et make de nixpkgs.
- Betaflight est GPL-3.0 : programme séparé, relié par UDP. Toute distribution devra fournir ses sources. Validation juridique avant une sortie commerciale.
- Le CLUF d'Unreal interdit toute combinaison qui imposerait une autre licence au moteur.
- **Priorité** : [Mesuré] les limites du compte interdisent toute priorité élevée. Prérequis : autoriser le temps réel ou un nice négatif dans la configuration NixOS (`security.pam.loginLimits`), à appliquer par l'utilisateur.
- **Réseau** : [Mesuré] Betaflight écoute sur toutes les interfaces, sans protection. Il vole donc dans un réseau isolé ; le jeu ne rend que 5761, sur 127.0.0.1, à Configurator. Si le système refuse l'isolement, un vol sans adversaire reste possible et le jeu avertit que les ports sont ouverts (décision 91).
- Licences des crates : contrôle par `cargo-deny`. `triple_buffer` est en MPL-2.0, avis et sources à fournir en cas de distribution.
- Rust 1.101.0, figé dans `rust-toolchain.toml`, édition 2024. Monter de version est un changement volontaire.

## 4. Approches étudiées

| Approche | Pour | Contre |
|---|---|---|
| **A. Bibliothèque Rust, plugin C++ mince** : choisie par l'utilisateur | Faible latence, testable sans Unreal | Un peu de C++ |
| B. Programme Rust séparé d'Unreal | Isolation des plantages | Synchronisation et cycle de vie en plus |
| C. Physique dans Unreal | Un seul environnement | Abandonne Rust, moins précis à grande vitesse |

`unreal-rust` est écarté : il annonce UE 5.0, se dit non prêt pour un vrai projet, et son dernier push date de mars 2026.

## 5. Architecture

```
Radio USB ─► thread radio ─┐
                           ▼
            thread de simulation (1 kHz) ◄─UDP─► Betaflight SITL ◄─TCP 5761─ Configurator
                           │
                    API C (table de fonctions)
                           │
              plugin C++ ─► Unreal : affichage, OSD, son
```

### Crates

| Crate | Rôle | Dépend de |
|---|---|---|
| `dscol` | Lecture et écriture du format de collision, partagée avec le générateur de cartes | bytemuck, blake3 |
| `drone-course` | Lecture et écriture de `course.json` (section 8), seule propriétaire du format | serde |
| `weather` | Scénario, monde, vent, densité. Calcul pur, voir le document météo | serde, rand_chacha |
| `drone-params` | Lecture, écriture et contrôle de `physics.toml` (annexe A). Seule propriétaire du format, partagée avec l'atelier | serde, toml, blake3 |
| `drone-power` | Équations moteur, hélice, batterie. Calcul pur, partagé avec l'atelier | drone-params |
| `drone-core` | Physique, capteurs, contacts. Ni thread, ni horloge, ni E/S | drone-params, drone-power, glam, parry3d-f64, rand_chacha |
| `drone-bf-link` | Codec UDP, conversions, superviseur SITL, client MSP | core |
| `drone-radio` | Lecture evdev, étalonnage, voies | evdev |
| `drone-runtime` | Session, boucle 1 kHz, tampons, pause, journal, vent, catalogue de contenus | les précédents, rtrb, triple_buffer |
| `drone-cabi` | `cdylib` exposant l'API C | runtime |
| `drone-headless` | Outil en ligne de commande : vol scripté, rejeu, mesures | runtime |

Le cœur s'utilise par `step(&mut State, &Inputs, &World, dt)`. `Inputs` porte l'environnement et cinq vents ENU (quatre moyeux, centre de poussée), calculés par `drone-runtime` une fois par ms depuis la pose de début de pas. `drone-core` ne dépend pas de `weather`. Le contrôleur de vol est un trait, afin de remplacer Betaflight par un faux dans les tests.

### Arborescence

```
rust/{Cargo.toml, rust-toolchain.toml, crates/}
Plugins/DroneSim/Source/{DroneSim/, ThirdParty/DroneCabi/}
extensions/etherfpv.base/data/drones/5inch-6s/
  physics.toml                     paramètres physiques, exemple de test
  betaflight.txt                   réglages CLI
external/                          Betaflight, récupéré par script, non versionné
scripts/{build-betaflight.sh, build-rust.sh, build-plugin.sh, editor.sh}
replays/                           vols de référence
```

## 6. Boucle de simulation

À chaque pas de 1 ms :
1. Lire la dernière commande moteur reçue, sans jamais attendre.
2. Appliquer les commandes d'Unreal (réapparition, pause).
3. Calculer 4 sous-pas de 0,25 ms, commande moteur constante.
4. Calculer les capteurs et envoyer un paquet FDM.
5. Envoyer les voies radio, à 500 Hz [À vérifier avec SITL ; repli à 100 Hz]. Le retard moyen passerait d'environ 11,5 à 2,3 ms.
6. Publier l'état et compléter le journal.

### Réapparition [Proposé]

Betaflight estime lui-même son attitude : après une téléportation, son estimation reste fausse un moment.
1. Le noyau force la voie d'armement au repos : le drone est désarmé.
2. Il est posé à plat, immobile, au point de départ, moteurs à zéro, batterie pleine. L'origine GPS ne change pas.
3. Pendant 0,2 s, le gyro simulé décrit la rotation vers l'horizontale, pour que l'estimation de Betaflight suive.
4. Il attend une attitude estimée à moins de 3° de l'horizontale. [Mesuré] Sans l'astuce de l'étape 3 : 0,36 à 1,02 s, 36 essais sur 36, même retourné.
5. Le pilote doit repasser son interrupteur par la position désarmée, puis réarmer.

Le cap n'est pas attendu : il peut mettre environ 4 s à se recaler, sans effet en Acro ni en Angle.

Les autres blocages d'armement (gaz non bas, radio absente, onglet CLI ouvert) sont **affichés au pilote** et ne provoquent jamais de relance. Betaflight n'est relancé que s'il ne répond plus. Le mode tortue ne fonctionne pas dans SITL. La réapparition en plein vol est hors V1.

### Cadence, trous et pause

- **Attente** : sommeil, puis courte boucle active. Au-delà de 5 ms de retard, la simulation ralentit au lieu de rattraper en rafale. Les retards sont comptés et visibles.
- **Tenue sous charge** : [Mesuré] machine peu chargée, 0,993 à 0,999 réponse par paquet ; avec 24 calculs concurrents, 0,64 et des trous jusqu'à 583 ms. La simulation **et** Betaflight reçoivent donc priorité et cœurs réservés.
- **Phase entre les deux boucles** : Betaflight suit sa propre horloge, plus lente que la nôtre d'environ 45 µs par seconde. [Mesuré, 27/12/2026, heure d'arrivée notée par le système] La réponse arrivait donc de plus en plus tard dans le pas, puis passait au suivant toutes les 20 s environ. Deux comptes à ne pas confondre : un **pas sans réponse** n'a reçu aucune commande nouvelle ; une **réponse perdue** arrive avec une autre dans le même pas et ne sert pas, seule la dernière compte. La **cadence** (réponses reçues par paquet, contrôlée à 0,99) compte aussi les réponses perdues, et cache donc une partie des pas sans réponse. Sur une trace de 69,2 s, décollage compris : 929 pas sans réponse (1,34 %) et 198 réponses perdues, soit une cadence de 0,9894. Ses 60 dernières secondes : 661, 75 et 0,9902. Les 929 pas sans réponse tombaient tous à moins de 200 µs d'un croisement, 927 à moins de 100 µs. Autres mesures de 60 s sans correction : cadence de 0,9896 à 0,9951.
- **Effet d'un pas sans réponse** : rien ne rattrape la commande qui manque ; la précédente dure 1 ms de plus. [Mesuré, en retirant une commande d'un vol scripté rejoué, sans correction par Betaflight] Écart de rotation : 0,02 °/s en médiane, 0,18 au p99, 23 au pire, pendant un ordre brusque. Le rejeu reste exact : le journal note les commandes reçues.
- **Correction** : Betaflight règle son horloge sur l'heure écrite dans nos paquets. `SitlLink` avance ou retarde cette heure de 0,05 % au plus pour que la réponse arrive au milieu du pas. [Mesuré] Cinq mesures de 60 s : 12, 0, 2, 2 et 0 réponses de moins que de pas, sur 60 000, cause de ce reste non cherchée ; réponses entre 480 et 610 µs après l'envoi en vol établi. Une commande est toujours lue au pas suivant, soit 1 ms après l'envoi de la mesure en temps réel, comme avant hors croisement. Le temps simulé et le journal ne changent pas. Au départ et après une pause, l'horloge de Betaflight se recale en une à deux secondes et des réponses manquent encore (110 environ après une pause de 10 s, comme avant).
- **Limite de la correction** : elle ne dépasse pas 500 µs par seconde. [Calculé, modèle de l'horloge de Betaflight] Si les deux horloges s'écartent davantage, les croisements reviennent ; en dessous, la réponse s'éloigne du milieu du pas d'environ 1 µs par µs/s d'écart. L'écart mesuré est de 45 µs/s.
- **Écart connu avec un vrai drone : retard de commande** : [Mesuré, vrai Betaflight] 60 impulsions de gyro sur 60 changent la commande lue dès le pas qui suit leur envoi. Or le calcul de ce pas part de l'instant simulé de cette même mesure : en temps simulé, le calcul et la transmission ne prennent aucun temps, seul le retard de l'ESC (0,25 ms dans la fiche du drone) sépare la mesure de son effet. Un vrai drone y ajoute le calcul et l'envoi. Ordre de grandeur : une période de boucle, 125 µs à 8 kHz, plus une trame DShot600, 27 µs (16 bits de 1,67 µs, [documentation de Betaflight](https://betaflight.com/docs/development/Dshot)), soit environ 0,15 ms. Aucune mesure publiée de bout en bout trouvée : [À caler]. Dans l'autre sens, notre commande est tenue 1 ms, contre 0,125 ms à 8 kHz. Corriger ce retard serait une décision de physique à part.
- **Trou de réponse** : la dernière commande moteur est gardée 20 ms, puis la simulation gèle comme en pause et l'affichage le signale. Elle reprend dès que Betaflight répond.
- **Calcul impossible** : après chaque sous-pas, un état ou une mesure qui n'est plus un nombre fini remet le drone au départ, comme une réapparition. Rien d'illisible ne part vers Betaflight ni Unreal. La cause arrive dans le texte de l'événement de phase, une fois par seconde au plus.
- **Dans la boucle** : ni allocation, ni verrou, ni écriture disque.
- **Pause** : [Mesuré] poursuivre les paquets à 1 kHz avec un `timestamp` avancé de 1 ns, état physique gelé, moteurs ignorés. Le drone reste armé après 10 s et repart sans à-coup en stationnaire. Couper le flux déclenche le failsafe.
- **Pause et réglages** : [Mesuré] l'horloge de Betaflight étant figée, MSP et Configurator ne répondent plus pendant la pause, puis reviennent à la reprise. [Proposé] Les réglages se font donc drone posé et désarmé, simulation en marche. L'interface l'indique.
- **MSP en pause** : le jeu suspend ses requêtes et vide les réponses en retard à la reprise.
- **Affichage** : le thread publie ses 8 dernières poses. Unreal interpole environ 2 ms dans le passé.

[Mesuré] À 1 kHz, une variation du gyro se voit sur les moteurs en 0,78 ms (médiane), 1,00 ms au plus sur 150 essais. Betaflight est compilé pour 1 kHz ; [Mesuré] une option de compilation permet 4 kHz, à étudier après la V1.

## 7. Modèle physique

**Repère interne [Proposé]** : SI, `f64`, monde ENU (X est, Y nord, Z haut), corps FLU (X avant, Y gauche, Z haut), quaternion corps vers monde.

**Environnement** : gravité g, densité ρ, vitesse du son et vent W(x) sont des entrées, jamais des constantes du code. Valeurs par défaut : 9,80665 m/s², 1,225 kg/m³, 340 m/s, vent nul. Densité nulle : aucune force d'air, sans division par ρ. La Terre et le temps calme imposent exactement ρ = ρ_ref, sans passer par une formule. L'environnement porte aussi `battery_r_factor` (1), `thin_air_factor` (1) et `mach_curve` (aucune) : à ces valeurs, le calcul est identique au bit près. Valeurs refusées au-delà de 25 m/s² et 10 kg/m³ (bornes du document des mondes) et de 50 m/s de vent [Supposé : le double du vent le plus fort de la météo]. On note `s = ρ/ρ_ref`, où ρ_ref est la densité du banc.

**État** : position, vitesse, attitude, moment cinétique total L (monde), 4 régimes moteur, charge et polarisation de la batterie, 4 facteurs d'état d'hélice fixés à 1 en V1. S'y ajoutent, pour un rejeu exact : filtre du gyro, position du générateur de bruit, commande retardée de l'ESC, étape de réapparition, temps et décalage du champ de vent.

- `m·v̇ = m·g + R·ΣF` ; `L̇ = R·Στ_ext`
- `ω = I⁻¹(Rᵀ·L − Σ sᵢ·J·Ωᵢ·ẑ)`, avec sᵢ = +1 pour un rotor antihoraire vu de dessus. Le couple de réaction et l'effet gyroscopique en découlent. Seul le couple aérodynamique des hélices est externe : `−sᵢ·Qᵢ·ẑ` sur le corps. Ωᵢ est relatif au châssis. `Kt = Ke = 1/kv`, KV en rad/s/V.
- Vitesse relative à l'air : `vaᵢ = Rᵀ(v − W(xᵢ)) + ω × rᵢ` à chaque moyeu, et de même au centre de poussée du châssis. `Vax` est sa partie selon l'axe, `v⊥` sa partie dans le plan de l'hélice.
- Chaque force d'hélice s'applique à son moyeu, la traînée du châssis à son centre de poussée.
- **Intégrateur** : point milieu en rotation, semi-implicite en translation. Position : `p += dt·(v + v⁺)/2`, exacte sous accélération constante. Moteurs : schéma semi-implicite stable, régime pris au milieu du sous-pas pour les forces.

| Élément V1 | Équation | Valeurs [À caler] |
|---|---|---|
| Châssis | | m 0,70 kg ; I (1,6 ; 2,1 ; 3,1)·10⁻³ kg·m² ; moteurs à ±0,078 m |
| Batterie 6S | `Vb = E(soc) − Vp − R0·I` ; `V̇p = (R1·I − Vp)/τ1` | 1300 mAh ; R0 32 mΩ, R1 16 mΩ, à 35 % près ; τ1 2,5 s ; E en table (annexe A) |
| Courant total | `I = Σ I_busᵢ + P_élec/Vb` ; `I_busᵢ = d_effᵢ·Imᵢ` | P_élec 10 W |
| ESC | `Im = borne((d·Vb − Ke·Ω)/R_eff, −I_frein, I_max)` ; `d_eff = (Ke·Ω + R_eff·Im)/Vb` | retard 0,25 ms ; courant **moteur** limité à 45 A, 20 A en freinage. **Commande nulle** (désarmé, batterie vide) : `Im = 0`, roue libre (ajouté le 28/12/2026, physique 2.0.0). Le frein à l'arrêt des ESC, « Brake on stop », se règle de 1 à 100 % ou se coupe ([manuel BLHeli_32](https://www.scribd.com/document/560339762/BLHeli-32-Manual-ARM-Rev32-x), cité par une recherche, page non ouverte) ; coupé par défaut [Supposé : rapporté par des utilisateurs, [forum](https://intofpv.com/archive/index.php/thread-11465.html)]. [Calculé] Depuis le stationnaire, l'hélice du 5 pouces s'arrête alors en 0,5 s environ, contre 0,05 s avec le frein d'avant ; durée « non calée », elle dépend du courant à vide de la fiche. Armé, Betaflight ne descend jamais à zéro : le vol ne change pas |
| Moteur | `J·Ω̇ = Kt·(Im − I0) − Q`, Ω jamais négatif | 1900 KV ; R_eff 0,18 Ω ; I0 1,2 A ; J 5·10⁻⁶ (cloche et hélice) |
| Poussée | `T = s·kf·Ω²·ct(j) + s·kh·v⊥²·min(max(ct(j), 0), 1)`, `j = 2π·Vax/(Ω·D)` | kf 1,52·10⁻⁶ ; D 0,127 m ; kh 5,5·10⁻³ N·s²/m² |
| Couple | `Q = s·kq·Ω²·cq(j)` | kq 1,76·10⁻⁸ |
| Traînée rotors | `F = −s·λ·Ω·v⊥` | λ 6·10⁻⁵ |
| Moment de translation | `τ = s·kM·Σ Ωᵢ·(v⊥y ; −v⊥x ; 0)` : le drone se cabre en avançant | kM 7·10⁻⁶ |
| Traînée châssis | `F = −½ρ·|va|·diag(CdA)·va` | CdA (0,010 ; 0,010 ; 0,025) m², fixée par la géométrie |
| Amortissement du châssis | `τ = −s·c2·|ω|·ω` | c2 10⁻⁵ N·m·s² |

**Portance éteinte avec la poussée** (audit de l'implémentation, 27/12/2026) : sans le dernier facteur, une hélice rendait jusqu'à 24,9 W de plus qu'elle ne recevait, vers 1 800 rad/s et 42 m/s en biais [Mesuré]. Avec lui, aucun gain de 200 à 3 200 rad/s et jusqu'à 80 m/s dans chaque sens [Mesuré]. Le stationnaire ne change pas ; en vol rapide, la portance kh baisse avec j, comme la poussée.

**Origine des valeurs** : kh, λ et kM viennent de l'audit sur quatre vols publiés d'un autre drone (870 g, 2020 KV) et restent [À caler]. L'étape 7, sur 36 vols, n'en a changé aucun : la règle fixée d'avance n'est pas respectée. λ = 4,06·10⁻⁵ reste candidat, soutenu sur les forces [Mesuré] mais pas en tangage ; il sera jugé avec kM. Le drone du jeu lui-même n'a été comparé à aucun vol. Détail : `docs/etudes/2026-12-27-calage-vols-reels.md`. Ces données couvrent environ 20 m/s. Dans les termes kh et kM, la norme de `v⊥` est donc bornée, direction gardée, à `min(v_perp_max, 0,25·Ω·D)`, avec `v_perp_max` = 25 m/s : ces termes s'annulent avec Ω. La portance kh est en plus bornée à `0,7·kf·Ω²` par hélice : [Calculé] sinon le drone flotterait gaz coupés. L'étape 7 n'a que 4 s de bas régime par groupe de vols : la borne reste [À caler]. [Calculé] Aucune énergie créée de 5 à 80 m/s ; le coefficient 0,25 reste [À caler].

**Moteur** : il n'y a plus de temps de réponse à régler, il découle de J, Ke et R_eff. [Calculé] 27 ms pour une petite variation près du stationnaire. R_eff est une résistance effective tirée d'un banc, valable avec son KV seulement.

**Hélice** : tables ct et cq de j = −0,3 à 1,5 ; ct est négatif au-delà de j0, où l'hélice freine. Hors table, valeurs bornées. À Ω nul ou très faible, les forces passent progressivement à la seule traînée, sans division par Ω.

**Batterie** : tension et courant se résolvent à chaque sous-pas par une sécante bornée partant de la tension précédente, avec repli sur la dichotomie, jamais par point fixe. [Mesuré] 0,05 µs au lieu de 0,63. S'il n'existe pas de solution, la tension est dite « effondrée » et les moteurs perdent leur puissance. Le freinage recharge la batterie. Les alertes utilisent la tension par élément corrigée de la chute immédiate, `(E(soc) − Vp)/N`, et non Vb, sinon une forte accélération couperait les moteurs : « Batterie faible » sous 3,5 V, « Posez-vous » sous 3,3 V ; charge nulle ou moins de 3,0 V pendant 1 s : moteurs arrêtés. L'OSD affiche Vb. S'il existe deux solutions pour la tension, on garde la plus haute.

**Contrôles** [Calculé]

| Cas | Résultat |
|---|---|
| [Banc publié](https://www.firstquadcopter.com/reviews/skystars-koko-2207-1950kv-review/) 2207 1950 KV, 23,1 V (30 474 tr/min, 1 605 g, 37,9 A), modèle réglé à 1950 KV | 31 177 tr/min, 1 652 g, 39,5 A : +2,3 %, +2,9 %, +4,2 % |
| Stationnaire, batterie à 24 V | 1 063 rad/s, 26 % de commande, 5,8 A au total |
| Plein gaz depuis le stationnaire, batterie pleine | poussée/poids 7,8 après 0,5 s ; 7,3 après 2 s ; 6,6 après 10 s |
| Freinage de 3 200 à 1 600 rad/s | 26 ms à 63 % avec les 20 A de freinage ; 39 ms sans freinage |
| Vitesse maximale en palier, batterie pleine | environ 145 à 150 km/h, incliné à 81° |

**Faiblesses connues** : [Mesuré] à bas régime, l'ancien modèle donnait 15 à 18 % de poussée en moins que le vol réel, cause indéterminée : I0 et R_eff se calent donc sur la zone 20 à 40 % des gaz du banc, pas seulement à plein gaz. [Mesuré, étape 7] Les accélérations angulaires ne sont pas calées : 8 vols de contrôle sur 12 dépassent encore 100 % sur au moins un axe. Cause principale trouvée, sans correction valable : le moment de translation dépend de l'avance axiale (`docs/etudes/2026-12-27-erreur-de-rotation.md`). kM reste [À caler].

**Erreur de pas** [Mesuré, 27/12/2026] : sur un vol mouvementé d'une seconde, l'écart avec un second calcul indépendant est proportionnel au pas. À 0,25 ms : 1,6 mm, 1 cm/s, 0,5° et 0,0705 rad/s ; à un pas 16 fois plus fin, 16 fois moins. L'ordre 2 de la section 12 ne vaut que rotors arrêtés. Limite connue, contrôlée avec une fiche figée.

**Capteurs** : gyro (biais, bruit blanc, passe-bas avant décimation), accéléromètre `f = Rᵀ(a_CG − g) + ω̇×r + ω×(ω×r)`, r allant du centre de gravité au capteur, chocs moyennés sur 1 ms, altitude bruitée. Plages : ±2000 °/s et ±16 g, appliquées après la correction de gravité (section 9). Le bruit utilise une graine explicite. Valeurs provisoires (écart-type) : gyro 0,1 °/s (biais nul après calibration, passe-bas à 400 Hz), accéléromètre 0,05 m/s², altitude 0,1 m.

**Drones personnalisés** : l'atelier de drones (`2026-12-27-atelier-de-drones-design.md`) produit `physics.toml`, au format de l'annexe A. Domaine visé : 65 mm 1S à 7 pouces 6S ; seul le 5 pouces est contrôlé en V1. Un champ inconnu, absent, hors bornes ou un tenseur d'inertie impossible est refusé, jamais remplacé. Les moteurs inclinés sont refusés en V1.

**Drone de référence** : `extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml`, le drone des vols publiés TII Racing, pilotable. Seul drone comparable à de vrais vols : sa poussée l'est, à 8,7 % près sur les 24 vols de calage. Ce n'est pas une comparaison indépendante : λ, kh, kM et CdA z ont été ajustés sur ces mêmes vols, avec centrage, retard et masse réajustés par montage (masse en butée sur l'un d'eux). Ses rotations ne sont pas calées ; sa poussée/poids (6,4 pour 7,5 publiés) et sa vitesse maximale (151 km/h pour 179) sont trop faibles [Calculé]. Il reste « non calé » : `docs/etudes/2026-12-27-drone-de-reference.md`.

**Changer de drone** : drone désarmé → lecture et contrôle du nouveau → `set_vehicle`, qui arrête l'ancien Betaflight et lance le nouveau sans toucher au décor, à la radio ni aux règles → comparaison avec les réglages Betaflight actifs. En cas d'échec, l'ancien drone est relancé. Un sens de rotation ou une disposition différents interdisent le vol, avec explication. Des PID différents sont seulement proposés.

**Calage** : la V1 démarre avec ces valeurs, dont plusieurs sont provisoires. [Décidé] Aucun drone réel n'est disponible pour des mesures. Le calage utilise des bancs publiés et des vols réels publiés (jeu TII Racing, CC BY 4.0). Méthode et critères sont dans l'atelier de drones, section 8. D'ici là, le projet indique « non calé ».

## 8. Collisions

[Proposé] **Le décor fixe est copié dans Rust. Unreal n'intervient pas dans les contacts.** À 40 m/s et 60 images/s, le drone avance de 67 cm par image : une détection par Unreal serait trop tardive.

- **Décor** : maillages de triangles en BVH (`parry3d-f64`, Apache-2.0).
- **Drone** : un cylindre plat par hélice et une boîte par pièce saillante (châssis, batterie, caméra). La hauteur de départ se calcule depuis le point le plus bas.
- **Détection** : filtre par boîtes englobantes, puis balayage **linéaire** à chaque sous-pas. [Mesuré] 0,06 à 1,7 µs par forme contre 1 million de triangles. Le balayage non linéaire est exclu : 1,4 à 3 ms par pas. À 35 rad/s, l'arc parcouru en un sous-pas s'écarte de la corde d'environ 1 µm.
- **Contacts établis** : normales issues de `contact` ou `contact_manifolds`, jamais du balayage, dont la normale est fausse en cas de recouvrement.
- **Réponse** : impulsions séquentielles, 8 itérations, frottement borné. Restitution nulle sous 0,1 m/s d'impact. Pénétration corrigée séparément, sans ajouter de vitesse. Arêtes internes des maillages neutralisées. Départ : e 0,3 et μ 0,5 [À caler].
- **Unreal** : drone cinématique, sans collision simulée.
- **Événements** : chaque choc remonte objet touché, point, vitesse et impulsion, avec répétitions limitées.

**Contrat avec le décor** : un fichier `.dscol` par niveau. **Cette section fait référence pour les deux projets.** Contenu, petit-boutiste, mètres, ENU :
- en-tête : signature, version, empreinte BLAKE3 du reste du fichier ;
- matériaux : identifiant, restitution, frottement ;
- maillages : sommets f32 dans leur repère local, indices u32, matériau par triangle ;
- instances : maillage, position f64, quaternion (w, x, y, z), échelle uniforme positive, identifiant d'objet ;
- capsules : deux extrémités f64, rayon, matériau, identifiant d'objet.

Une version inconnue ou une empreinte fausse est refusée.

**Limite de finesse** (`dscol`, à la lecture et avant toute écriture) : au plus 256 petits triangles par case de 25 cm alignée sur l'origine du monde, toute la scène posée ; au plus 128 grands triangles qui traversent une même case, ou un nombre un peu plus bas si le contrôle rapide ne peut pas trancher [Mesuré : 0,2 ms par pas à 256, plus de 1 ms à 512] ; un câble y compte pour 4 triangles, soit 32 câbles au plus [Mesuré : 0,46 ms par pas au pire à 32, 1,7 ms à 128] ; au plus 350 triangles, petits et grands, câbles comptés pour 4, dans un bloc de 3 × 3 × 3 cases, soit tout ce que le plus grand drone peut toucher à la fois [Supposé : 28 de plus que la plus dense de 1 400 cartes ordinaires, qui en compte 322. Durées à refaire au calme, prises sur une machine occupée, au p99 par pas, en vol puis au contact : pile de pneus 54 à 68 µs et 123 à 149, tuyau 63 à 76 et 126 à 155, 324 cubes séparés 57 à 76 et 164 à 215, 7 portiques l'un dans l'autre 134 à 158 et 457 à 517. Le but de 60 et 150 µs n'est donc pas démontré ; les portiques confondus sont refusés par le contrôle du parcours] ; 2 millions de triangles distincts, 10 millions posés, 100 000 objets. Au-delà, un pas de vol pourrait dépasser 1 ms.
 Deux origines possibles :
- **carte générée** : écrit directement par le générateur Rust ;
- **niveau fait à la main** : exporté par une commande d'éditeur depuis les acteurs marqués `DroneCollision`. L'éditeur transmet sommets, instances, portiques et départ à Rust ; seules `dscol` et `drone-course` écrivent les fichiers. L'export lit le maillage source (`GetSourceModel(0)`), pas la version simplifiée de Nanite, charge toutes les cellules du niveau, et réoriente les triangles car le passage d'Unreal vers ENU est une réflexion.

**`course.json`**, propriété de `drone-course`, accompagne tout `.dscol`. Mètres, degrés, ENU, azimut depuis l'est dans le sens antihoraire :

```json
{
  "schema": 1,
  "start": { "position_m": [0, 0, 0.05], "azimuth_deg": 90 },
  "gates": [{ "id": "g1", "kind": "gate", "center_m": [0, 20, 1.5], "azimuth_deg": 90, "tilt_deg": 0, "width_m": 1.5, "height_m": 1.5 }],
  "passes": [{ "gate": "g1", "direction": 1 }],
  "finish": 0,
  "default_laps": 3
}
```

C'est le seul point de départ de référence. `kind` vaut `gate`, `flag` ou `hurdle` ; un drapeau ajoute son côté imposé. Un passage cite un objet, qui peut servir deux fois. Le nombre de tours du mode de jeu prime. **Empreinte de carte** : `.dscol` et `course.json` ensemble ; toute carte, même faite à la main, a un manifeste.

L'empreinte est enregistrée dans un asset du niveau. Le vol est refusé si elle diffère du `.dscol`. Un décor en streaming dont l'extraction est interdite (Google 3D Tiles) est incompatible.

## 9. Liaison Betaflight

Octets petit-boutistes, encodés champ par champ.

| Flux | Port | Contenu |
|---|---|---|
| FDM vers BF | UDP 9003 | 18 f64, 144 octets : timestamp, gyro[3], accel[3], quaternion wxyz, vitesse[3], position[3], pression |
| Radio vers BF | UDP 9004 | f64 puis 16 u16, 40 octets, ordre AETR, 1000 à 2000 |
| Moteurs de BF | UDP 9002 | 4 f32 de 0 à 1 : arrière droit, avant droit, arrière gauche, avant gauche |
| MSP Configurator | TCP 5761 | UART1, un client |
| MSP du jeu | TCP 5762 | UART2, activé par la configuration CLI |

**Conversions depuis ENU/FLU**
- Gyro et force spécifique : `(x, −y, −z)`. Au repos : (0, 0, −9,80665).
- Quaternion : `(w, x, −y, −z)`. À plat face au nord : (√½, 0, 0, −√½).
- Vitesse : ENU, inchangée.
- Position : longitude, latitude, altitude, avec écart horizontal inversé autour du premier paquet. L'origine reste fixe jusqu'à l'arrêt du processus.
- La pression est ignorée par Betaflight, qui la recalcule depuis l'altitude.

Sens de rotation par défaut : moteurs arrière droit et avant gauche horaires, les deux autres antihoraires. [Mesuré] `yaw_motors_reversed` inverse le lacet dans Betaflight : le sens des rotors simulés doit correspondre, sinon le vol est refusé.

**Gravité d'un autre monde** : l'accéléromètre envoyé est multiplié par `9,80665/g`, puis borné à ±16 g. Si g < 0,5 m/s² : facteur 1, mode Angle interdit avec explication, réapparition contrôlée par le gyro seul. Voir le document des mondes.

**Superviseur**
- Dossier propre à chaque drone, contenant `eeprom.bin`.
- Premier lancement : réglages chargés par `--config`. Le code retour ne suffit pas : [Mesuré] il peut valoir 0 malgré 292 erreurs. Chercher `###ERROR` dans la sortie. Ensuite, l'eeprom de l'utilisateur n'est jamais écrasée sans demande explicite.
- **Eeprom abîmée** : [Mesuré] Betaflight remet alors tout à zéro sans prévenir. Avant chaque lancement, le jeu vérifie empreinte et version du fichier ; après, il lit `last reset`. En cas de problème, il propose la version précédente. 20 versions gardées, ainsi qu'un texte lisible.
- **Démarrage** : [Mesuré] des paquets FDM envoyés trop tôt peuvent faire planter Betaflight. Attendre que le port 5762 réponde, puis 1 s. [Mesuré] Un port MSP naissait fermé ou muet dans 18 % des démarrages, 31 % sur une machine chargée ; cinq essais de suite pouvaient alors échouer (4 lancements sur 840). Cause : le thread TCP de Betaflight détruit une connexion que son thread principal est en train de créer. Pendant le démarrage seulement, Betaflight reçoit donc un seul cœur ; et jamais de prise Unix, dont l'attente laissait passer l'autre thread. Depuis : 1 reprise sur 420 au calme, 0 sur 840 en charge. Sans priorité temps réel, l'effet n'est pas garanti.
- **Réglages requis** contrôlés à chaque lancement : MSP sur UART2, récepteur, protocole moteur PWM (avec DShot, moteurs muets sans erreur), `pid_process_denom = 1`, `min_command = 1000`, `max_aux_channels = 14`, armement sur AUX1 en position haute, et là seulement (lu par MSP ; [Décidé] la réapparition désarme par cette voie, et l'interrupteur physique se choisit à l'étalonnage). S'il en manque un, ou si le port 5762 reste fermé, le jeu l'explique et propose une réparation. Copie de l'eeprom avant toute réparation.
- Prêt : premier paquet moteur reçu et MSP actif. L'armement reste impossible environ 5 s.
- Sortie avec code 0 (sauvegarde dans Configurator) : relance. Plantage : moteurs à zéro, message dans Unreal et relance manuelle.
- Muet avant le départ, aucun moteur encore commandé : relance après 3 s [supposé], deux fois au plus, puis arrêt avec un conseil. Jamais en vol ; une relance demandée ou une sauvegarde repose le drone, et compte comme un nouveau départ. Cause inconnue (décision 86) : l'état de ses threads et de ses ports UDP est ajouté à `betaflight-muet.txt` avant chaque relance.
- En vol après dix réponses [supposé]. [Mesuré] Boucle principale arrêtée, Betaflight envoie quand même deux paquets : un au démarrage, un au premier paquet reçu. Départ normal : en vol au pas 11 ou 12 (20 départs).
- Option 3D : refusée avec les autres réglages requis, car ses ordres sortent de 0 à 1.
- État lu par MSP : périmé après 1 s de vol sans nouvelle lecture [supposé] ; l'armement est alors bloqué.
- Arrêt : SIGTERM, puis SIGKILL après 2 s.
- **Orphelin** : [Mesuré] Betaflight survit à la mort du jeu. `PR_SET_PDEATHSIG` et fichier PID ; au démarrage, un ancien processus du jeu est identifié par son exécutable et son dossier, puis arrêté.
- Port occupé par un autre programme : erreur claire. Betaflight partage ses ports UDP sans avertir, le contrôle se fait donc avant le lancement.

**MSP** : le jeu lit les modes, l'armement et ses blocages sur le port 5762. Configurator garde le port 5761. [Mesuré] Les deux fonctionnent en même temps. La tension de l'OSD vient de la batterie simulée : [Mesuré] Betaflight lit 0 V dans SITL. Sa compensation de chute de tension est donc inactive.

**Cap** : le champ magnétique simulé contient 2° de déclinaison. La configuration CLI contient `mag_calibration = 1,1,1` et `mag_declination = 20`. [Mesuré] Sans la première, le cap est faux.

**Configurator** : la version de bureau se connecte en TCP. La version web exige un relais (`websockify`), non testé.

**Réglages accessibles** [Mesuré] : rates, PID, feedforward, filtres fixes, TPA, angle maximal, modes et profils agissent. La compensation de batterie est acceptée sans effet. Le jeu marque chaque réglage « agit » ou « sans effet ici ». Écriture : lire la structure MSP, changer un champ, réécrire, relire, sauvegarder drone désarmé. L'eeprom de Betaflight fait foi en vol ; le texte sert aux copies et aux changements de version.

**Import d'un `diff all` publié** : par un traducteur, jamais tel quel. Il garde rates, PID et modes, force les réglages requis, signale les lignes ignorées et refuse une version inconnue. Attention : le sens de D a changé après la 4.5.

**Limites connues** : ni filtre RPM, ni notch dynamique, ni OSD dans SITL. Les réglages de filtres ne sont pas transposables à un vrai drone. Un petit correctif, publié en GPL, activerait batterie, filtre RPM, notch dynamique et OSD : décision après le premier vol.

## 10. Radio

- Radio USB en mode joystick, lue par evdev dans un thread Rust. `fuzz` du pilote Linux mis à 0, radio réservée (`EVIOCGRAB`) pour qu'Unreal ne la lise pas aussi. Une manette n'est pas réservée : Unreal la lit pour la pause et les menus. En vol, seul Options sert au jeu ; il ne peut pas être une commande de vol.
- [Vérifié, code public d'EdgeTX, d'OpenTX 2.3 et de `hid-input.c` de Linux] Une radio EdgeTX ou OpenTX s'annonce en USB comme « Game Pad » : ses boutons commencent à 0x130, comme ceux d'une manette. Elle se reconnaît à ses identifiants (1209:4F54) ; tout autre appareil sans croix directionnelle est aussi une radio.
- **Un seul destinataire** des manches, choisi par Rust : MENU ou DRONE. Au menu désarmé, toutes les voies envoyées sont neutres. En pause armée, les dernières voies sont maintenues ; la reprise demande de réaligner les gaz : le vol reste arrêté jusque-là, avec un repère à l'écran. Le décompte prévu ensuite n'est pas fait. On ne sort du menu qu'avec l'interrupteur d'armement vu en bas.
- Étalonnage par appareil (minimum, centre, maximum, inversion, affectation), enregistré dans `~/.config/drone-simul/`.
- **Où étalonner en V1** [Proposé] : commande guidée `drone-headless radio`, dans un terminal. L'écran dans Unreal viendra avec les menus.
- Le noyau peut forcer la voie d'armement au repos (réapparition). Aucune autre voie n'est modifiée. Sans radio, la réapparition envoie des manches au repos le temps de désarmer.
- Aucune courbe ajoutée : Betaflight applique les rates.
- Débranchement : arrêt de l'envoi, donc vrai failsafe Betaflight.
- Manette de jeu acceptée, avec un avertissement : ses manches courts et leur centrage des gaz gênent la précision. Clavier pour le développement seulement.
- [Décidé] Première mise au point avec une **manette de jeu** (DualSense). L'étape 3 se fait donc avec la manette, puis se vérifie avec la radio. Réglages d'étalonnage séparés par appareil.
- Avec la manette, armement par un bouton à bascule. Manche des gaz relâché = zéro ; seule la moitié haute compte (décision de l'utilisateur, 27/12/2026). Un second bouton (Carré) choisit Angle ou Acro (AUX2). Sur une radio, l'étalonnage apprend l'interrupteur de mode.

## 11. API C et plugin

Un seul symbole : `ds_get_api(version)`, qui renvoie une table de fonctions ou NULL.

**`DsSession*` est le seul objet exposé, dès la V1.** Une session possède radio, décor, environnement, règles et 1 à 8 **places** ; la V1 en accepte une. Une place possède un drone simulé et son Betaflight. Rien d'autre du multijoueur n'est construit en V1.

| Groupe | Fonctions |
|---|---|
| Session | `create`, `destroy`, `start`, `set_paused`, `load_map`, `set_environment`, `poll_events`, `get_stats`, `start_recording`, `stop_recording`, `last_error` |
| Place | `set_vehicle`, `choose_vehicle`, `reset`, `sample` |
| Contenus (version 7) | `open_catalog`, `catalog_view`, `close_catalog`, `open_map` |
| Jeu (étape 4 des modes) | `load_game`, `game_command`, `get_game_state` |
| Réglages | `set_input_owner`, `read_raw_channels`, `calibrate_radio`, `get_supervisor_state`, `bf_get_settings`, `bf_set_settings` |
| Profils (étape 4 des modes) | `profile_get`, `records_get` |

- **Appels longs** (Betaflight, décor, sauvegarde) : ils rendent un numéro de demande, et la fin ou l'erreur arrive par `poll_events`. Le Game Thread n'attend jamais.
- **Contenus** : désignés par un identifiant (`etherfpv.base/terrain-ecole`), que le catalogue transforme en données vérifiées ; jamais par un chemin du projet Unreal. Voir le document des extensions.
- **Version** : plugin et bibliothèque sont livrés ensemble ; version exactement égale exigée.
- **Environnement** : `set_environment` est refusé drone armé, sauf commande datée écrite au journal.
- **Propriétaire dans Unreal** : un sous-système de `GameInstance`, jamais l'acteur drone.
- **Threads** : radio, simulation, superviseur et MSP, écriture disque.
- **Démarrage** : contenus validés, décor, environnement, règles, Betaflight, simulation, radio. **Arrêt** : ordre inverse, journal vidé en dernier.

**Événements** : type, numéro de pas de 1 ms, identifiant de drone, objet, données. File bornée, pertes comptées. L'identifiant de drone existe dès la V1, avec un seul drone. Pauses et gels sont signalés, pour un chronométrage exact. Le passage des portiques se calcule dans Rust à chaque pas : à 60 images/s, Unreal en manquerait.

- Structures `repr(C)` à taille fixe, avec tests de taille et d'offset des deux côtés. En-tête généré par cbindgen.
- `create` reçoit un tampon pour son message d'erreur. `sample` interpole côté Rust, sur l'horloge de la simulation, avec un retard donné en secondes.
- `destroy` arrête Betaflight et joint tous les threads. La bibliothèque n'est libérée qu'ensuite.
- L'appelant fournit les tampons. Rust ne garde aucun pointeur. `DsSession*` s'utilise depuis le Game Thread uniquement.
- `panic = "unwind"`, `catch_unwind` à chaque entrée et dans les threads. Après un panic, la simulation est en défaut et doit être recréée. Cela ne protège pas d'un accès mémoire invalide ni d'un débordement de pile.
- Conversion vers Unreal côté C++ : position `100·(x, −y, z)`, quaternion `(w, −x, y, −z)`.
- `glam` suit la version exigée par `parry3d-f64` (0.33.x pour parry 0.31.1), afin d'éviter deux jeux de types.
- Bibliothèque chargée par `GetDllHandle`. En développement, chaque version est copiée sous un nom unique avant chargement.
- Pas de LTO croisé avec Unreal, pas de `target-cpu=native`.

**Dans Unreal** : un acteur drone, une caméra FPV (angle 0 à 60°, 25° par défaut ; champ horizontal 90 à 130°, 120° par défaut ; 4:3 ou 16:9), un OSD dessiné par le jeu (tension, courant, mAh, temps, armement, vitesse, alertes de batterie), le son de chaque moteur selon son régime physique, et un terrain de test avec portiques, murs, poteaux et câbles.

**Latence** : réglages Unreal choisis pour le délai manche-image (`r.VSync`, `r.OneFrameThreadLag`, `r.GTSyncType`, `t.MaxFPS`), délai mesuré. Aucune latence ajoutée volontairement.

**Journal de vol**, écrit dès la V1 par blocs versionnés, un bloc inconnu étant ignoré :
- en-tête : versions, `physics.toml` complet, réglages Betaflight, environnement, graines, empreintes de la carte et du mode de jeu ;
- flux : numéro de pas, commandes moteur **appliquées**, voies radio, état armé et mode de vol lus dans Betaflight, commandes de jeu, pauses, gels, réapparitions, portiques ;
- contrôle : empreinte de l'état chaque seconde, état complet toutes les 10 s.

Un journal d'une autre version du jeu est rejoué ; s'il s'écarte ou ne se lit plus, le message nomme la version.

[Calculé] Environ 2,2 Mo par minute, voies à 500 Hz. Betaflight ne se rejoue pas à l'identique : ce sont donc ses commandes qui sont enregistrées. **Fantôme** : fichier à part, positions et attitudes à 50 Hz, 72 ko par minute, lisible même après un changement de physique.

## 12. Tests et acceptation

| Niveau | Contenu |
|---|---|
| Physique | Chute libre sans traînée (4,903325 m en 1 s, à 10⁻⁹ m), stationnaire (1 063 rad/s avec les valeurs ci-dessus), plein gaz statique à 5 % du banc publié, chute rotors arrêtés (21,2 m/s), moment cinétique conservé, énergie à 10⁻⁵ sur 10 s de culbute à 21 rad/s, rotors arrêtés, tenseur d'inertie plein, erreur divisée par 4 en rotation quand le pas est divisé par 2, rotors arrêtés, moteur immobile à commande nulle, courant sous la limite à plein gaz, tableau de contrôle de la section 7 à 3 % des valeurs du modèle, et à 5 % du banc publié |
| Réalisme | Vitesse maximale, freinage moteur, courant et gaz en stationnaire, comparés à des fourchettes publiées. Les fourchettes et leurs sources sont fixées avant l'étape 7 ; d'ici là, étiquette « non calé » |
| Environnement | Terre, Mars, Titan, Lune : stable, aucun NaN ; g nulle ; changement refusé drone armé |
| Paramètres | Chaque champ physique de `physics.toml` (hors identité, provenance, caméra, `frame_origin_m`, `usable_fraction`, `bf_required`) a un effet dans le bon sens ; drones A, B puis A : mêmes états ; centre de gravité décalé ; 65 mm et 7 pouces stables ; hélices inversées ; densité nulle ; fichiers piégés refusés |
| Batterie | Tension effondrée sans blocage du calcul ; trois alertes dans l'ordre ; moteurs arrêtés à vide |
| Fantôme | À moins de 1 cm du vol d'origine |
| Propriétés | Aller-retour des repères sous 10⁻⁶ rad, quaternion unitaire, aucun NaN |
| Contacts | Aucune traversée d'un mur ou d'un câble de 1 cm à 80 m/s, de face, en rasant, sur bords et coins ; drone posé 10 s sans dériver ; glissement régulier sur un sol en triangles ; énergie après choc jamais supérieure de plus de 0,1 % |
| Vrai SITL | Une instance par test sous `unshare -rn` avec `lo` activé, dossier temporaire |
| Rejeu | Journal complet (moteurs, graine, paramètres, empreinte du décor, pauses, réapparitions) : mêmes états bit à bit, même machine et même binaire |
| Unreal | 30, 60 et 144 images/s, image bloquée 2 s, pause, panic provoqué, Betaflight tué en vol, 20 cycles Play/Stop sans processus restant, `.dscol` périmé refusé, 30 min de vol |

| Critère avec le vrai SITL | Seuil |
|---|---|
| Réponses moteurs par paquet, 60 s à 1 kHz | ≥ 0,99 |
| Réaction gyro vers moteurs | p99 < 2 ms |
| Coût d'un pas de physique, vent compris | p99 < 60 µs hors contacts, < 150 µs avec |
| Même coût, au ras d'un mur sans le toucher | [Mesuré] p99 de 102 µs le long d'une façade détaillée : au-dessus de 60 µs, affiché sans être jugé |
| Retard de réveil du thread de simulation | p99 < 200 µs, une fois la priorité réglée |
| Sous charge (compilation de shaders) | aucun trou de plus de 20 ms, une fois la priorité réglée |
| Pas en retard | < 0,1 % |
| Sens des trois axes, de l'accélération et du cap | corrects, cap à ±3° |
| Taux obtenu par rapport à la consigne | ±5 % |
| Perte radio | moteurs à 0 en moins de 2,5 s |
| Pause de 10 s | reste armé |
| Réapparition | armable en moins de 2 s, 20 essais dans des attitudes variées |
| MSP | ports 5761 et 5762 actifs ensemble |

Le script officiel `sitl_harness.py` ne sert pas de référence : son cap est faux de 180° face au firmware, et la lecture du code montre l'accélération X et le lacet inversés.

## 13. Étapes

0. **Essai Unreal** : lancement sous `steam-run`, plugin minimal chargeant une bibliothèque Rust, Betaflight lancé, cadence de 1 kHz mesurée avec l'éditeur en charge, essai graphique sur la Radeon 890M. [Mesuré] Réussi le 27/12/2026, sauf la tenue sous charge avec priorité, à mesurer : [résultats](../../etudes/2026-12-27-etape-0-resultats.md).
1. `drone-params`, `drone-power`, environnement réglable, corps rigide, moteurs, batterie, aérodynamique et contact avec un sol plan, avec tests.
2. Codec, superviseur et boucle 1 kHz : premier vol scripté avec Betaflight, mesures sous charge.
3. Radio, étalonnage, réapparition et Configurator, puis **première image** : session minimale, sol plat et caméra dans Unreal, pour juger la sensation de vol au plus tôt.
4. Collisions complètes, avec des `.dscol` de test produits par Rust.
5. API C complète et programme de test en C.
6. Plugin Unreal, export du `.dscol`, terrain de test, OSD, son.
7. Calage sur les vols réels publiés, puis V2, en commençant par le propwash.

L'étape 0 est jetable : elle peut remettre en cause l'approche avant que le reste soit construit. Les étapes 1 à 5 n'ont pas besoin d'Unreal, sauf la première image de l'étape 3.

**Rapidité** : [Mesuré] un prototype complet hors contacts, vent turbulent compris, prend 11 µs par pas de 1 ms en moyenne et 28 µs au p99 ; quatre drones restent sous 31 µs au p99. Le risque n'est pas le calcul mais le réveil du thread : jusqu'à 403 µs de retard sans priorité.

**Diagnostic** dès l'étape 2 : journal texte horodaté, sortie de Betaflight conservée, compteurs de retards et de paquets perdus.

## 14. Risques

| Risque | Réponse |
|---|---|
| Paramètres irréalistes | Fichier TOML, bancs et vols réels publiés |
| 1 kHz irrégulier avec Unreal chargé | Mesure à l'étape 0, priorité et cœurs réservés, puis approche B : les crates le permettent |
| Unreal sous NixOS | `steam-run`, sinon conteneur |
| Mémoire du BVH pour un grand décor | Découpage en zones, à traiter avec le décor de Paris |
| Changement du SITL | Version figée, tests d'intégration avant toute mise à jour |

## 15. Laissé au réalisateur

Noms internes, découpage des modules, format exact du journal, disposition des octets du `.dscol`, réglage de l'attente active, disposition de l'OSD, forme du terrain de test, outils d'intégration continue.

## Annexe A : `physics.toml`

Format de référence, propriété de `drone-params`. Repère FLU, origine au centre de gravité, unités SI. `params_blake3` couvre les seuls paramètres physiques et sert aux records.

```toml
format = "drone-physics"
schema = 1
frame = "FLU"
origin = "cg"               # toutes les positions partent du centre de gravité
rho_ref_kg_m3 = 1.225       # air de référence de kf et kq

[identity]
drone_id = "etherfpv.base/5inch-6s"
drone_rev = 3
generator = "drone-calc 0.1.0"
sheet_blake3 = "…"
params_blake3 = "…"

[body]
mass_kg = 0.70
inertia_kg_m2 = [[1.6e-3, 0.0, 0.0], [0.0, 2.1e-3, 0.0], [0.0, 0.0, 3.1e-3]]
frame_origin_m = [0.0, 0.0, -0.01]   # origine du châssis vue du centre de gravité
imu_pos_m = [0.0, 0.0, 0.0]
cop_m = [0.0, 0.0, 0.0]      # centre de poussée du châssis
cda_m2 = [0.010, 0.010, 0.025]
c2_n_m_s2 = 1.0e-5

[battery]
cells = 6
chemistry = "lipo"          # lipo ou lihv
capacity_c = 4680.0         # 1300 mAh
usable_fraction = 0.80      # pour l'autonomie de l'atelier, sans effet en vol
soc = [0.0, 0.05, 0.10, 0.20, 0.50, 0.80, 1.0]
ocv_cell_v = [3.00, 3.45, 3.55, 3.62, 3.78, 4.01, 4.20]
r0_ohm = 0.032              # pack entier
r1_ohm = 0.016
tau1_s = 2.5
electronics_w = 10.0
esc_delay_s = 0.00025

[motor.a]
kv_rad_s_v = 198.968        # 1900 tr/min/V
r_eff_ohm = 0.18
i0_a = 1.2
i_drive_max_a = 45.0        # courant moteur, minimum moteur et ESC
i_brake_max_a = 20.0

[prop.a]
diameter_m = 0.127
kf_n_s2 = 1.52e-6
kq_n_m_s2 = 1.76e-8
lambda_n_s2_m = 6.0e-5
kh_n_s2_m2 = 5.5e-3
km_n_s2 = 7.0e-6
v_perp_max_m_s = 25.0       # borne de v⊥ dans les termes kh et kM
j = [-0.3, 0.0, 0.45, 0.9, 1.5]
ct = [1.15, 1.0, 0.6, 0.0, -0.9]
cq = [1.05, 1.0, 0.75, 0.2, -0.6]

# Ordre Betaflight imposé. spin : +1 antihoraire vu de dessus.
# j_rotor_kg_m2 : cloche du moteur et hélice.
[[rotor]]
name = "rear_right"
pos_m = [-0.078, -0.078, 0.0]
spin = -1
motor = "a"
prop = "a"
j_rotor_kg_m2 = 5.0e-6
[[rotor]]
name = "front_right"
pos_m = [0.078, -0.078, 0.0]
spin = 1
motor = "a"
prop = "a"
j_rotor_kg_m2 = 5.0e-6
[[rotor]]
name = "rear_left"
pos_m = [-0.078, 0.078, 0.0]
spin = 1
motor = "a"
prop = "a"
j_rotor_kg_m2 = 5.0e-6
[[rotor]]
name = "front_left"
pos_m = [0.078, 0.078, 0.0]
spin = -1
motor = "a"
prop = "a"
j_rotor_kg_m2 = 5.0e-6

# Boîtes ; le noyau crée un cylindre par rotor.
[[box]]
pos_m = [0.0, 0.0, 0.0]
half_m = [0.09, 0.03, 0.025]

[camera]                    # pour Unreal, sans effet physique
pos_m = [0.07, 0.0, 0.01]
tilt_rad = 0.436
fov_h_rad = 2.09

[bf_required]               # comparé aux réglages actifs ; différent = vol refusé
mixer = "QUADX"
yaw_motors_reversed = false

[provenance]
"motor.a.r_eff_ohm" = { src = "calcule", sigma = 0.25 }
"body.cda_m2" = { src = "suppose", sigma = 0.50 }
```
