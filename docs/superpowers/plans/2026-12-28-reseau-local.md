# Jeu en réseau local, plan

**But** : deux à huit amis, sur le même réseau local, font une course ; le duel vient après. Suit `2026-12-27-complement-reseau-design.md` et la section 8 de `2026-12-27-multijoueur-ia-design.md`.
**Hors sujet** : Internet, places tenues par l'ordinateur dans une partie en réseau, liste automatique des parties.

Lu dans `groupe-2` (3695672). Aucun code n'est écrit. **[Essayé]** : petit essai hors du dépôt, le 28/12/2026. **[Vérifié]** : source publique ouverte le même jour. **[Supposé]** : à régler.

## Règles qui ne bougent pas

1. Rien n'écoute sur le réseau tant que le joueur n'a pas choisi « Ouvrir une partie ». Quitter ferme le port.
2. Aucun code réseau avant la fin du lot N1 : tous les Betaflight de la machine isolés, celui du joueur aussi, chez l'hôte comme chez l'invité.
3. Un pair n'agit jamais sur le vol local : ses messages servent à afficher et à classer, rien d'autre.
4. Ni nom, ni pseudo, ni adresse, ni invitation, ni secret dans les journaux : seulement « place 3 ».

## Écarts entre la conception et le code

| Conception | Code | Correction la plus petite |
|---|---|---|
| Betaflight du joueur isolé | Partage le réseau de la machine et écoute partout | Lot N1 |
| Ports relus en TCP et UDP, IPv4 et IPv6 | Seulement `/proc/net/tcp` | Lire les quatre tables |
| `drone-session` : places, départ commun, classement | N'existe pas ; lots R et S de la course ouverts | Les finir avant N3 |
| Retards cumulés dans le temps officiel | `Game::lost` ne les compte que par tour | Lot R |
| 60 poses par seconde | La session garde 8 pas et se lit à chaque image | Une pose par image, 60 au plus. Sous 60 images par seconde, on en envoie moins ; elles sont datées |
| Message fiable de 16 Kio | Rien n'en demande tant | 1 Kio |
| Temps compté par chaque machine | Deux horloges à 100 ppm d'écart divergent de 18 ms en 3 min [calculé], pour un seuil de 10 ms | Passages datés à l'heure de l'hôte, écart remesuré chaque seconde |

## Bibliothèque : `quinn`, avec trois verrous

**CVE-2026-142232 n'a pas de version corrigée** [Vérifié, 28/12/2026] :
- la fiche dit « jusqu'à 0.11.19 », et 0.11.19 (30/09/2026) est la dernière version publiée ;
- demande de version corrigée [n° 3117](https://github.com/quinn-rs/quinn/issues/3117) ouverte, sans réponse ; correctif [n° 3120](https://github.com/quinn-rs/quinn/pull/3120) proposé par un tiers, non fusionné : ne pas le recopier ;
- la base OSV ne signale rien pour 0.11.19 : **aucun outil ne nous préviendra**.

**Pourquoi rester** [Vérifié, `assembler.rs` de 0.11.19] : la liste sans borne n'existe qu'en lecture **sans ordre**. Un flux commence en lecture ordonnée ; il garde alors 1 024 morceaux au plus après regroupement. La fenêtre du flux, 64 Kio, n'avance pas au-delà d'un trou. `read_to_end` lit sans ordre.

1. **Interdit par l'outil** : `rust/clippy.toml`, `disallowed-methods` : `quinn::RecvStream::read_to_end` et `read_chunk`. Le contrôle rapide échoue si quelqu'un les appelle.
2. **Peu à remplir** : un flux bidirectionnel par invité, aucun flux à sens unique, fenêtres de 64 Kio, datagrammes en attente bornés à 32 Kio, migration et 0-RTT coupés.
3. **Avis relus** : `cargo deny check advisories` au niveau complet, et la page des avis de `quinn` avant chaque version publiée. Faille grave sans parade essayée : jeu en réseau retiré de cette version.

`quinn` 0.11.12, `quinn-proto` 0.11.19 et `quinn-udp` 0.5.16 au minimum. Sans les options par défaut : seulement `runtime-tokio` et `rustls-ring`. L'option `log` écrirait des adresses dans nos journaux, et `platform-verifier` ne sert pas : seule l'empreinte compte.

**Autres choix regardés** : `quiche` compile BoringSSL et laisse la boucle à écrire ; `s2n-quic` ne documentait pas de datagrammes à l'audit du 27/12, et je ne l'ai pas revérifié. **Secours** si `quinn` devient inutilisable : TLS sur TCP avec `rustls`. Bien plus simple, mais une perte retarde toutes les poses suivantes d'un aller-retour au moins ; à mesurer avant de le retenir.

## Lot N1 : isoler Betaflight (rien d'autre avant)

Le jeu a trop de threads pour s'isoler lui-même : le système refuse. **Solution** :

- pas de programme de plus. `isoler.sh` et `drone-pilot` isolent un programme entier : le jeu y perdrait le réseau local dont la partie a besoin. Le même code sert donc dans un enfant du jeu (`fork`), qui crée l'espace, y ouvre des prises, les transmet et finit aussitôt ;
- chaque Betaflight, configuration et relances comprises, rejoint l'espace juste avant de démarrer. Tout passe déjà par `Running::spawn` ;
- `SitlLink::with` accepte déjà une prise toute faite ; `MspClient` en prend une par connexion, dans une réserve de 16, et la rend.

[Essayé] En Python, avec un parent à deux threads : UDP et TCP passent entre le parent et un programme isolé ; ses ports 9003 et 5762 sont invisibles dans les tables de la machine et lisibles par `/proc/<pid>/net` ; l'espace survit à la mort du programme qui l'a créé. **Non essayé** : sous `steam-run`, depuis Unreal, cadence à 1 kHz.

- [x] `Network::Shared` (aujourd'hui, avec Configurator) ou `Network::Own`, choisi par `Session::start_on`. L'écran des réglages Betaflight est isolé aussi (décision 91) ; le fermer pendant une partie (N5).
- [x] `exposed_ports()` : lit `tcp`, `tcp6`, `udp` et `udp6` de la machine. 9002, 9003, 9004, 5761 ou 5762 présent : partie refusée, avec le port. Relu à chaque relance de Betaflight.
- [ ] Isolation refusée par le système (Ubuntu 24.04) : partie refusée, avec la raison. Jamais de contournement.

| Essai | Échoue si |
|---|---|
| Vol isolé 60 s : au moins 0,99 réponse par paquet, aucun long trou ; idem sous `steam-run` | la prise est mal transmise |
| Aucun port de Betaflight dans les quatre tables, au lancement, pendant la configuration, après une relance | un seul lancement oublie l'espace |
| Un autre programme tient 9003 en UDP sur IPv6 : partie refusée | on ne relit que `tcp` |
| Isolation rendue impossible : refus, aucun port ouvert | on continue sans isolation |
| Thread de vol mort : son Betaflight isolé aussi | entrer dans l'espace a effacé ce lien |

**Reste à prouver** : la cadence sur 60 s, avec et sans `steam-run`, machine calme ; puis dans Unreal.

La sécurité et la cadence se jugent à part : les ports dans `tests/sitl.rs`, quelle que soit la charge ; la cadence par l'étape `cadence-isolee` de `scripts/verifier.sh mesures`, seuil 0,99 inchangé, « NON MESURABLE » si la machine est chargée.

**Condition (décision 57)** : aucun code n'ouvre de partie tant que `Network::Own` n'est pas prouvé dans Unreal, sous `steam-run`, à 1 kHz. Depuis la décision 91, tout vol du jeu est isolé, avec un relais sur 127.0.0.1:5761 que `exposed_ports()` compte aussi : une partie en réseau devra le fermer. `DRONE_RESEAU=isole` devant le lancement du jeu refuse le vol au lieu d'ouvrir les ports. Toute autre valeur refuse le vol.

- [ ] **Avant toute ouverture de partie : relire les ports pendant toute la partie.** Aujourd'hui, `exposed_ports()` n'est lu qu'au lancement et à la relance d'un Betaflight isolé. Un Betaflight en solo ouvert ensuite, par un autre jeu ou par Configurator, écoute partout et passe inaperçu. Relire à l'ouverture, à chaque entrée d'invité, puis chaque seconde [supposé] ; port vu : partie fermée, avec la raison. Essai : un Betaflight ordinaire lancé en pleine partie la ferme.

**Relecture indépendante** : faite le 28/12/2026. Isolation tenue hors d'Unreal : Betaflight refusé depuis la machine et depuis un faux voisin, aucun reste après un arrêt forcé.

**Relecture indépendante obligatoire** avant N2. Les vols en solo gardent `Shared` : rien ne change pour eux.

## Lot N2 : `drone-net`, sans jeu

**Avant la première prise réseau (décision 57)** : les trois verrous de `quinn` existent et ont été vus échouer.

Un thread, à priorité normale, avec `tokio`. Il échange avec la session par deux files bornées, sans jamais attendre : poses pleines, la plus ancienne est jetée ; événements pleins, le pair est exclu. S'il s'arrête ou plante, la partie en réseau finit et le vol continue.

**Invitation** : version, adresse, port, empreinte SHA-256, secret de 128 bits, somme de contrôle. Une par place, usage unique, 15 min [supposé]. L'invité vérifie empreinte **et** signature TLS avant d'envoyer le secret ; l'hôte compare en temps constant. Certificat neuf à chaque partie, jamais sur disque. Ensuite, jeton de reprise.

**Adresses** : 10/8, 172.16/12, 192.168/16 et fc00::/7, des deux côtés, après conversion des IPv4 écrites en IPv6. Écoute sur l'adresse choisie seulement. Port UDP 47810, non attribué [Vérifié, liste de l'IANA], modifiable.

**Messages**
- Pose, en datagramme, binaire et de taille fixe : place, numéro, date, position, vitesse, attitude, régimes ; environ 50 octets. L'hôte regroupe : 7 poses, 350 octets.
- Tout le reste, une ligne de texte par message sur le flux ordonné, comme `drone_pilot::message`. Le compteur de débit de `Reader` devient public et sert aux deux.

| Reçu | Limite [supposé] | Au-delà |
|---|---|---|
| Connexions sans secret valable | 4 ensemble, 1 par adresse, 5 s, 1 par seconde et par adresse ; adresse prouvée d'abord (`Retry`) | refusées |
| Poses | 1 200 octets, 120 par seconde et par invité | jetées |
| Lignes | 1 Kio, 50 par seconde, rafale de 100 | exclu |
| Nombres | finis ; attitude de norme 1 à 0,01 près ; carte plus 50 m ; moins de 100 m/s ; date qui avance, jamais plus de 10 ms dans le futur | jetés ; exclu après 10 en 10 s |
| Pseudo | 1 à 20 caractères affichables ; « Pilote 3 » par défaut, jamais le nom du compte | refusé |

L'hôte écrit lui-même la place dans chaque pose : un invité ne parle jamais pour un autre.

| Essai | Échoue si |
|---|---|
| NaN, infini, date figée ou future, vitesse de 101 m/s, place d'un autre | une seule règle manque |
| Mauvaise empreinte ; certificat copié sans sa clé : refus, secret jamais envoyé | on ne compare que l'empreinte |
| Invitation usée, expirée, annulée, abîmée : quatre refus distincts | le secret resservirait |
| Adresse publique, de chaque côté ; IPv4 publique écrite en IPv6 | la conversion manque |
| 10 000 connexions muettes, puis 10 millions de messages au hasard (niveau complet) : aucun plantage, mémoire + 50 Mo au plus | une file n'a pas de borne |
| Flux par octets, un paquet sur deux perdu : mémoire + 1 Mo au plus | la fenêtre n'est pas bornée |
| Journal d'une partie complète : ni adresse, ni pseudo, ni invitation | l'option `log` revient |

**Limite dite** : un client `quinn` normal ne sait pas envoyer les trous exacts de l'attaque. Contre elle, la preuve est l'interdiction par `clippy` et la lecture du code, pas un essai.

## Lot N3 : course en réseau, sans Unreal

Attend les lots **R** (`Contest` : grille, départ, classement, retards) et **S** (`drone-session`). Le réseau n'ajoute aucune règle de course.

- [ ] Entrée : mêmes versions, physique, carte, météo, monde et catégorie de drone ; ce qui manque est nommé.
- [ ] Horloge : 20 échanges, le plus rapide gardé, puis un par seconde ; corrigée peu à peu, jamais par saut en vol.
- [ ] Départ annoncé 3 s avant. Une place pas prête : départ annulé, place nommée.
- [ ] Passages datés à l'heure de l'hôte. L'hôte refuse un passage hors d'ordre, daté du futur, ou qui demande plus de 100 m/s depuis le précédent. Il ne prouve pas l'honnêteté : on joue entre proches, rien n'entre dans les records solo.
- [ ] Affichage dans le passé : 100 ms plus les trajets, 200 ms au plus. [Calculé] D'invité à invité, au pire : 2 × 70 ms de trajet et 2 × 17 ms d'attente, soit 174 ms ; il reste de quoi couvrir une pose perdue.

**Deux bancs** : relais d'essai en Rust avec graine (pertes, retards, désordre), à chaque contrôle ; deux espaces réseau Linux avec `tc netem`, au niveau complet. Conditions « dures » : 50 ms par trajet, ± 20 ms, 2 % de pertes, 100 ppm de dérive, 3 s de décalage.

| Critère, conditions dures | Seuil |
|---|---|
| Même passage vu par deux machines, après 3 min | moins de 10 ms d'écart |
| Âge d'une pose affichée | 200 ms au plus |
| Images où un adversaire est prolongé faute de pose | 1 % au plus [supposé] |
| Saut à l'arrivée d'une pose, hors coupure | 0,10 m au plus pour 99,9 % des images [supposé] |
| Débit sortant de l'hôte à huit places | 2 Mbit/s au plus |
| **Vol local, face à un pair muet, bavard, menteur, à 1 octet par seconde, puis parti** | au moins 0,99 réponse par paquet, aucun long trou, aucun ralentissement, dérive sous 0,1 m : mêmes seuils que `killed.rs` |
| Huit places, 10 min, sept d'entre elles simulées sans Betaflight | mêmes seuils pour le vol local |

Chaque essai est d'abord vu échouer : horloge corrigée une seule fois, file sans borne, lecture bloquante, contrôle de vitesse retiré.

## Lot N4 : coupures

| Sans pose [supposé] | Effet |
|---|---|
| moins de 250 ms | mouvement prolongé |
| 250 ms à 2 s | figé, transparent, « signal faible » |
| 2 à 10 s | caché ; retour par le jeton, passages faits entre-temps envoyés et contrôlés |
| plus de 10 s | place abandonnée pour la manche, tours confirmés gardés |

- [ ] Coupures de 0,2 ; 1 ; 5 et 15 s : l'effet du tableau, tours exacts après 5 s.
- [ ] Hôte tué : invités prévenus en 11 s au plus ; chacun finit son vol seul ; aucun processus restant.
- [ ] Exclu qui revient avec son jeton : refusé. Jeton utilisé deux fois : la nouvelle connexion remplace l'ancienne.

## Lot N5 : dans le jeu (`Plugins/` et `drone-cabi`)

Attend N4, le lot J (course jouable) et une branche libre sur `Plugins/`. **Seul lot qui touche Unreal.**

- [ ] API : ouvrir, inviter, rejoindre, prêt, exclure, quitter, état des places. Numéro libre à la réunion.
- [ ] Écrans : « Ouvrir une partie » (adresse, port à autoriser, places), « Rejoindre » (coller l'invitation), salon, résultats. Refus en français, avec quoi faire.
- [ ] Toujours affiché : les adresses sont visibles entre l'hôte et ses invités ; Configurator indisponible ; **« expérimental, jamais essayé entre deux ordinateurs »**.
- [ ] Absent dans l'éditeur d'Unreal, à cause de son serveur sans mot de passe.
- [ ] Licences ajoutées à la liste du jeu.
- [ ] Acceptation : le jeu et un vol automatique dans deux espaces réseau, 10 min ; ports de la machine : exactement un de plus, en UDP, puis zéro.

**Première version jouable : fin de N5.**

## Lot N6 : duel

Attend le duel local (décision 53), puis N5. Deux places. L'hôte arbitre avec l'historique des poses ; plus de 250 ms entre la visée et les poses vues : touche annulée. Absent 10 s, en une fois ou au total : abandon (décision 21) ; hôte parti : sans vainqueur. À écrire en détail quand le duel local existera.

## Ordre

| Lot | `Plugins/` ou `drone-cabi` | Attend |
|---|---|---|
| N1 isolation | non | **rien** ; seul à modifier `drone-bf-link` |
| N2 `drone-net` | non | N1 relu |
| N3 course | non | N2, lots R et S |
| N4 coupures | non | N3 |
| N5 jeu | **oui** | N4, lot J |
| N6 duel | **oui** | N5, duel local |

N1 sert même sans réseau : il permet plusieurs jeux sur une machine. Pendant N1 et N2, R et S avancent à côté. Relectures : N1, N2 (par quelqu'un qui cherche à entrer), N4, N5.

## Risques

| Risque | Réponse |
|---|---|
| Cadence perdue par l'isolation | Mesurée en N1, avant tout le reste ; non tenue, pas de réseau |
| Nouvelle faille de `quinn` | Trois verrous, réseau retiré de la version, secours TCP |
| Wi-Fi réel, pare-feu, autre Linux | **Non prouvé** : écrit à l'écran jusqu'au premier essai réel |
| Machine hostile du même réseau | Peut gêner les entrées, pas les joueurs déjà entrés ; saturer le réseau reste possible |

## Décisions, acceptées le 28/12/2026 (n° 57)

1. `quinn` gardé malgré l'absence de version corrigée, avec les trois verrous.
2. Prises transmises depuis un espace isolé, au lieu d'un processus séparé pour tout le vol du joueur.
3. Passages datés à l'heure de l'hôte.
4. Pas de place « ordinateur » dans une partie en réseau, au début.
5. Résultats en réseau tenus à part, jamais dans les records solo.
