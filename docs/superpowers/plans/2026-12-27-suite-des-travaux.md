# Suite des travaux : feuille de route

Date : 27/12/2026. Ce document donne l'ordre et les dépendances ; le détail est dans chaque plan.
Règle : pas de code sans conception approuvée, puis plan écrit. « Terminé » veut dire fusionné dans `main` après contrôle complet, relecture et essais.

## Où en est chaque module

| Module | Fait | Reste | Conception | Plan |
|---|---|---|---|---|
| Moteur physique | vol, chocs, Betaflight, batterie | rotations et traînée à caler | approuvée | `realisme-rotations`, en rédaction |
| Extensions | étape 1 : catalogue | jeu empaqueté, installation, première extension | approuvée | étape 2 à écrire |
| Menus | accueil, avant-vol, pause | commandes, image, son, Betaflight | approuvée | étapes 2 et 3 à écrire |
| Générateur de cartes | étapes 1 à 4 | ouvertures variées, `module add`, étape 5 | approuvée | `cartes-ruines`, à écrire |
| Aspect des cartes | essais hors du jeu | ambiances, matériaux, manga | approuvée | à écrire |
| Dégâts | étapes 1 à 4, en fusion | raccords : records, leçons, atelier | approuvée | étape 5 dans la vague C |
| Météo | étapes 2 à 4, avant fusion | marges de vent, pluie, nuit | approuvée | étapes 5 et 6 à écrire |
| Modes de jeu | contre-la-montre et vol libre dans le menu | chronomètre, records, fantôme, leçons | approuvée | `modes-vague-1`, en rédaction |
| Atelier de drones | fiches et batterie de base | composants, autonomie, écran | approuvée | `atelier-etapes-1-a-5`, en rédaction |
| Tiny Whoop, intérieur | drone provisoire, première pièce | drones calés, maison | approuvée | avec l'atelier ; maison à écrire |
| Mondes | gravité et densité | Mars, puis Titan et Lune | approuvée | à écrire |
| Multijoueur et IA | rien | course contre l'ordinateur, puis agent IA | approuvée, étapes 1 à 3 | à écrire |
| Duel laser, réseau, poursuite en forêt | rien | tout | compléments en rédaction | après accord |
| Examen de télépilote | étape A | 60 questions, écrans, exercices | approuvée | étape B en tâche de fond |

## Ordre

### Vague A : finir ce qui est ouvert
1. Dégâts réalistes.
2. Météo dans le jeu : elle modifie les mêmes fichiers que les dégâts, donc après eux.
3. Aspect des cartes : ambiances, puis matériaux, puis manga. Le bando de freestyle entre au catalogue avec son temps couvert.
4. En parallèle, hors d'Unreal : `cartes-ruines` ; cause de l'écart de `map-check` sur la plongée dans la tour.

### Vague B : réalisme et jeu, en parallèle
5. Rotations et traînée.
6. Modes de jeu, vague 1 : contre-la-montre complet d'abord, puis records et fantôme, puis cinq leçons.

### Vague C : rendre le jeu complet
7. Atelier, étapes 1 à 4, sans Unreal : peut commencer pendant la vague B.
8. Jeu empaqueté sur cette machine. À faire tôt : c'est le plus grand inconnu, et toute extension en dépend.
9. Menus, étapes 2 et 3 : commandes, image, son, réglages Betaflight.
10. Raccords des dégâts, puis écran de l'atelier et Tiny Whoop calés.

### Vague D : élargir
11. Course contre l'ordinateur, puis agent IA. L'essai avec un vrai agent est payant : accord de l'utilisateur.
12. Mars : l'essai du drone martien avec Betaflight décide de la suite. Puis Titan et Lune.
13. Maison pour Tiny Whoop ; forêt du club, sans poursuite.
14. Météo : vent selon la carte, pluie, neige, nuit.
15. Installation des extensions, puis première extension gratuite.

### Vague E : après accord sur les compléments
16. Poursuite en forêt, duel laser, puis réseau local.

**Tâche de fond** : examen de télépilote, étape B. Elle ne retarde jamais le reste.

## Ce qui ne peut pas se faire en même temps
- `drone-cabi` et `Plugins/DroneSim` : une seule branche ouverte à la fois. Aujourd'hui : dégâts, puis météo, puis aspect, puis modes de jeu.
- `map-core` et `map-cli` : une seule branche.
- Unreal : une compilation ou un essai à la fois ; une mesure de temps, machine calme.

En parallèle sans gêne : bibliothèques Rust nouvelles (`drone-rules`, `drone-pilot`, `drone-profile`, atelier), études, plans et questions d'examen.

## Décisions attendues de l'utilisateur
1. Compléments : duel laser, réseau, poursuite en forêt.
2. Essai payant d'un agent IA.
3. Modèle de la radio commandée, pour ses réglages.
