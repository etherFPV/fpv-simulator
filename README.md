# fpv-simulator

Simulateur de drones FPV quadrimoteurs, piloté par le vrai firmware Betaflight et affiché dans Unreal Engine 5.9.

> **État : première version jouable, pas encore publiée.** Il n'y a rien à télécharger : il faut compiler le jeu. **Aucun drone n'est encore calé sur de vrais vols.**

## In English

An FPV quadcopter simulator: Rust physics, the real Betaflight firmware (SITL build) running as a separate process, Unreal Engine 5.9 rendering. A first playable version exists, with menus in French and English, but nothing is released yet: you have to build it, on Linux, with your own Unreal Engine install. **No drone is calibrated against real flights yet**, and the game says so. Independent project, not made or endorsed by Betaflight or Epic Games.

## Ce que le jeu fait aujourd'hui

- **Vol** : physique calculée 1 000 fois par seconde ; Betaflight 2026.12.2, non modifié, tient le rôle du contrôleur de vol.
- **Drones** : un 5 pouces, un 5 pouces de référence, un petit drone caréné de 65 mm et un drone martien. Un [atelier](docs/atelier-de-drones.md) permet de changer hélices, moteurs et batterie.
- **Modes** : vol libre, contre-la-montre avec records et fantôme, course et duel laser contre l'ordinateur.
- **Leçons** : cinq leçons de pilotage, et trois exercices de préparation A2, marqués « brouillon non relu ». Ils ne remplacent ni l'examen, ni l'entraînement avec un vrai drone.
- **Cartes** : anneau de portiques, bâtiment abandonné, pièce, maison, terrain d'école et arène de duel. Un [générateur](docs/generateur-de-cartes.md) en crée d'autres.
- **Météo et mondes** : dix météos, avec vent et rafales ; Mars, Titan et la Lune.
- **Dégâts** : un choc peut casser les hélices. En vol libre, on répare et on repart.
- **Commandes** : radio USB, manette ou clavier. Pour une manette, modes de manches 1 à 4.

## Ce qui est réaliste, et ce qui ne l'est pas encore

Une valeur vient d'une source publiée, ou porte l'étiquette « supposé » ou « à caler ». Le jeu affiche « non calé » quand il le faut.

| Partie | État |
|---|---|
| Contrôleur de vol | Vrai code de Betaflight, version ordinateur. Il reçoit l'inclinaison exacte du drone, alors qu'une vraie carte l'estime. Sans filtre RPM, ni notch dynamique, ni mode tortue |
| 5 pouces de référence | **Non calé.** Poussée comparée à de vrais vols publiés : 8,7 % d'écart, sur les vols qui ont servi au réglage. Trop faible au départ (−15 %) et en vitesse maximale (−16 %). Rotations non calées |
| Les autres drones | **Non calés** : valeurs provisoires ou supposées |
| Drones de l'atelier | **Non calés** : performances calculées |
| Vent et turbulence | Turbulence non calée ; vent inexact au ras des murs |
| Mars, Titan, Lune | Calculés, non calés |

Détail des mesures et des échecs : [drone de référence](docs/etudes/2026-12-27-drone-de-reference.md), [comparaison aux vols réels](docs/etudes/2026-12-27-calage-vols-reels.md).

## Installer et essayer

Le jeu n'a été essayé que sous **NixOS** (Linux x86-64). Les scripts se servent de `nix`, `nix-shell` et `steam-run` ; ailleurs, il faudra les adapter.

Il faut aussi :
- **Unreal Engine 5.9**, installé depuis Epic Games, dans `~/UnrealEngine/5.9` ou à l'endroit donné par `UE_ROOT` ;
- **Rust**, par `rustup` : la version est fixée par `rust/rust-toolchain.toml`.

Depuis la racine du dépôt :

```bash
scripts/build-betaflight.sh        # télécharge et compile Betaflight, à part
scripts/unreal.sh compiler         # compile la physique et le jeu
nix-shell --run scripts/decors.sh  # facultatif : images et arbres gratuits ; demande aussi node
scripts/unreal.sh voler            # ouvre les menus
```

Sans les décors, les cartes se volent aussi, avec un aspect plus simple.

**Piloter.** La radio (USB, mode joystick) ou la manette est reconnue seule ; elle s'étalonne dans les réglages, ou par `rust/target/release/drone-headless radio`. Clavier, pour le développement : Entrée arme, Page haut et Page bas règlent les gaz, les flèches inclinent, Début et Fin tournent, Retour arrière repose le drone.

**En vol.** Échap, P ou Options (manette) met en pause et permet de quitter. Pour reprendre à la radio ou à la manette, remettre d'abord les gaz au repère affiché.

**Sans passer par les menus** : `scripts/unreal.sh voler -DroneCarte=bando`, ou `-DroneModele=whoop-65-1s`. `scripts/unreal.sh essai` fait un vol automatique.

**Régler Betaflight.** Dans « Ton drone », Betaflight ouvre l'établi : drone posé, USB branché, batterie débranchée. Le [site officiel](https://app.betaflight.com) s'y connecte tout seul dans le navigateur, sans rien installer (essayé avec Chrome sous Linux ; impossible si le jeu ne peut pas isoler Betaflight du réseau, et il le dit). Ou bien le vrai [logiciel Betaflight](https://github.com/betaflight/betaflight-app/releases), à installer à part, s'y connecte à `tcp://127.0.0.1:5761` ; une sauvegarde y garde les réglages pour les vols de ce drone. S'il n'est pas trouvé, donner son chemin dans `DRONE_BETAFLIGHT_APP`. Les rates et le mode Angle se règlent aussi dans le jeu. Ce projet n'est ni réalisé ni approuvé par Betaflight.

**Jeu sans l'éditeur** : `scripts/empaqueter.sh` le prépare dans `travail/paquet/sortie/`. Il demande les décors et 30 Go libres.

## Ce qui vient ensuite

En cours : préparer son drone comme en vrai. Le choix du drone et l'établi sont dans le jeu ; rien de cette liste n'y est encore.

1. Interrupteurs, liste avant vol et boîte noire.
2. GPS et maintien de position.
3. Affichage (OSD) de Betaflight.
4. Compilation du firmware depuis le jeu, facultative.

Le calage des drones reste la priorité de fond. Repoussés à plus tard : véhicules à suivre, jeu en réseau, autres exercices A2, suite des dégâts.

## Organisation

```
rust/        physique, liaison avec Betaflight, règles, cartes, atelier
Plugins/     plugins Unreal : vol et menus (C++)
Source/      projet Unreal
extensions/  contenus du jeu : drones, réglages Betaflight, cartes, météos, leçons
maps/        documents d'origine des cartes
config/      fiche de mesure du calage
scripts/     compilation, lancement et contrôles
empaquetage/ fichiers du jeu installable
essais/      essais techniques et mesures
docs/        conception, plans, études et décisions
```

Le générateur de cartes et l'atelier ont chacun un serveur MCP pour les agents IA ; aucun n'a encore été essayé avec un agent réel.

À lire : [conception du noyau de vol](docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md), [décisions](docs/decisions.md), [règles et budget des tests](docs/tests.md).

## Ce que ce dépôt ne contient pas

- **Unreal Engine** : à installer depuis Epic Games, sous son propre contrat.
- **Betaflight** (GPL-3.0) : téléchargé et compilé à part par un script, à une version figée. Il communique avec le simulateur par le réseau local de l'ordinateur et n'est jamais lié à son code.
- **Images et modèles de tiers, données géographiques, catalogues de fabricants**. Le script des décors télécharge les siens chez leurs auteurs.

## Participer

Les tickets sont bienvenus. Le code n'est pas encore assez stable pour des contributions.

## Mises à jour et versions

- **Bibliothèques Rust** : Dependabot propose des mises à jour chaque lundi. Contrôles verts : elles sont fusionnées seules, sauf si une bibliothèque de calcul (`glam`, `parry3d-f64`, `rand_chacha`…) change : il faut alors les essais de vol sur une machine équipée. `libm` et `rmcp` restent figées.
- **Actions GitHub** : proposées aussi, fusionnées à la main.
- **Version** : `version` de `rust/Cargo.toml`, puis une étiquette git du même numéro (`v0.1.0`). GitHub contrôle le code et prépare un brouillon avec les outils Rust pour Linux. Il devient public seulement quand un responsable le publie.
- **Jeu complet** : `scripts/empaqueter.sh`, sur une machine où Unreal est installé. GitHub ne peut pas le compiler.

## Licence

Code : [Apache-2.0](LICENSE). Contenus de `extensions/` : [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.fr). Police B612 : [OFL 1.1](Plugins/DroneUi/Resources/Polices/OFL.txt). Sources dans [NOTICE](NOTICE). Copyright 2026 etherFPV contributors.

Projet indépendant : il n'est ni fait ni approuvé par l'équipe Betaflight ou par Epic Games. Le nom Betaflight sert seulement à dire avec quoi le jeu fonctionne. Les marques citées appartiennent à leurs propriétaires.
