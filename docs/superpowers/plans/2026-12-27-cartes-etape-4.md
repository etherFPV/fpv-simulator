# Générateur de cartes, étape 4 « Agents » : plan

**But** : un agent IA crée, lit, corrige et vérifie une carte par le serveur MCP `drone-map mcp`, sans pouvoir écrire ailleurs que dans le dossier de travail ni publier.

**Document** : conception du générateur de cartes, approuvée le 27/12/2026, sections 4, 5, 8, 9, 11 et 13, corrigée par l'audit du serveur (« validée avec réserves »). Règles de test : `docs/tests.md`.

## Sources vérifiées le 27/12/2026
| Quoi | Constat | Source |
|---|---|---|
| Spécification MCP | 2026-07-28 est la version courante ; 2025-11-25 la précède. Plus d'échange `initialize` : chaque requête porte sa version ; `server/discover` obligatoire | modelcontextprotocol.io/specification, publications GitHub |
| `rmcp` | 3.17.0, 22/12/2026, Apache-2.0, Rust 1.88. Répond dans les deux versions | crates.io, code de la crate |
| `schemars` | 1.2.3, 12/10/2026, MIT | crates.io |
| Claude Code | Demande 2026-07-28 aux serveurs stdio ; réponse de plus de 50 000 caractères mise dans un fichier ; sans réponse ni progression, un appel stdio échoue après 30 min | code.claude.com/docs/en/mcp |

## Contraintes communes
- Entrée et sortie standard seulement. `rmcp` figé, sans ses options réseau.
- Aucun outil ne prend un chemin, une extension, une commande ou une adresse.
- Une seule source par règle : bornes, identifiants et textes sont contrôlés dans `map-core` et `content-id`, puis exposés.
- Rien n'est dit « contrôlé » hors du verdict du contrôle, pour une révision et un drone.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| `map_publish` ne publie pas : il vérifie et rend la commande à taper | Choix par défaut jusqu'à décision de l'utilisateur | Appeler `Workspace::publish` au lieu d'écrire la commande |
| Chaque appel d'outil tourne dans un sous-processus de `drone-map`, avec mémoire et durée limitées | Annulation, délai, mémoire et plantage réglés au même endroit | Garder le sous-processus pour la génération seule |
| L'agent choisit `map_id` ; il n'est pas inventé par le serveur | C'est déjà le nom du dossier et du contenu publié | Un champ |
| `map_generate` gardé, sans qualité | Seul moyen de savoir qu'une carte se construit (`TOO_DENSE`, retouches en conflit) avant l'étape 3, et il dépose le paquet que l'humain peut voler. Aperçu et final sont identiques aujourd'hui | Le retirer quand `map_validate` rendra les mêmes constats |
| Listes découpées en pages de 20 000 caractères | 4 665 objets font 337 000 caractères | Une constante |
| `rmcp` sans ses macros | Une erreur d'argument doit avoir nos codes, pas ceux du protocole | Rien à défaire |

## Erreurs trouvées dans la conception
| Sujet | Constat | Choix de ce plan |
|---|---|---|
| `build_id` pour contrôler et voir | Le paquet n'a plus les points de contournement, `v_max_mps`, `target_lap_s` ni la révision | `map_validate` et `map_render` prennent `carte@révision` |
| `ref` = `carte@version` | Un paquet publié ne contient pas son document | Refusé, avec l'explication |
| `override_set` a un champ `op` | L'opération elle-même est déjà nommée par `op` | L'objet est dans un champ : `override`, `element`, `layer` |
| Taille et nom de la carte | Aucune opération ne les change après la création | `map_set` ajoutée |
| `revert_to` | Peut changer un élément verrouillé sans le dire | `LOCKED` |
| `map_publish` marqué « demande une action de l'utilisateur » | La marque dépend du client | Remplacée par la publication humaine |
| 2 générations « pour toute la machine » | Un verrou commun serait hors du dossier de travail | 2 par dossier de travail |
| Identifiants | 64 caractères et `.` dans `content-id`, 48 sans `.` dans `map-core` | Règle de `content-id` ; les noms anciens restent lisibles |

## Points à surveiller
1. Annulation pendant une écriture : la révision existe en entier ou pas du tout.
2. Serveur tué : son sous-processus s'arrête aussi.
3. Consigne cachée dans un nom, un motif ou un message d'erreur.
4. `maps`, `.cache` ou une carte remplacés par un lien symbolique.
5. Deux serveurs sur la même révision.

### Tâche 1 : textes, identifiants, fichiers temporaires
- [x] Caractère invisible refusé dans un nom de carte et dans un motif, avec le filtre du catalogue.
- [x] Un nom accepté à la création est accepté partout ; un nom ancien se lit encore.
- [x] Deux fils écrivent le même paquet : aucun échec, vu en échec d'abord.
- [x] `maps` remplacé par un lien : refusé.

### Tâche 2 : erreurs structurées
`code`, `path` (avec l'identifiant : `elements/g03`, pas un rang), `message`, `allowed`, `fix`, `retryable`, et les autres problèmes du même document.
- [x] Deux éléments faux : deux problèmes rendus en une fois.
- [x] `OVERRIDE_CONFLICT` et `LOCKED` ; `put` respecte `locked`.

### Tâche 3 : opérations d'édition, dans `map-core`
`apply(&mut Document, &[EditOp])`. Bornes des couches dans une table, lue par le contrôle et par le catalogue.
- [x] Lot atomique ; élément verrouillé refusé, sauf déverrouillage avant dans le lot.
- [x] Changer un élément ne change que lui.
- [x] Chaque borne annoncée est celle du contrôle.

### Tâche 4 : serveur, avec `map_catalog`, `map_create`, `map_get`, `map_edit`
- [x] Mêmes réponses dans les deux versions du protocole.
- [x] Noms des outils et de leurs paramètres figés par un essai.
- [x] Révision périmée refusée, avec la dernière révision ; deux serveurs : un seul gagne.
- [x] Pages : tout est rendu une fois, aucune page trop longue.

### Tâche 5 : sous-processus et limites
- [x] Appel annulé, délai dépassé, mémoire dépassée, serveur tué : le calcul s'arrête, aucun fichier partiel.
- [x] Cache borné, les plus anciens d'abord. Nombre de cartes et de révisions borné (celui des cartes, 1 000, n'a pas d'essai).
- [x] Message trop long, chemins piégés, liens : refusés sans rien écrire.

### Tâche 6 : `map_generate`, `map_publish`, `map_validate`, `map_render`
- [x] `map_publish` n'écrit rien et ne parle jamais d'extension.
- [x] `map_validate` et `map_render` branchés sur l'étape 3 dès que sa branche est prête.

### Tâche 7 : documentation et essai réel
- [x] `docs/generateur-de-cartes.md` : ligne de configuration, règles d'interdiction du client et leurs limites.
- [x] 6 demandes et un script de notation. Réussite : révision finale contrôlée et demandes chiffrées respectées, 6 cycles au plus. Écrits dans `essais/agents/`, jamais lancés avec un agent : seulement avec l'accord de l'utilisateur.

## Écarts au plan
- `map_validate` et `map_render` prennent aussi `drone`, facultatif : le contrôle et le tracé en dépendent.
- La fin de session laisse 5 s aux appels en cours, règle de `rmcp`. L'essai qui le mesure n'est lancé que par le contrôle complet.
- Une retouche fait construire la carte avant d'écrire la révision, dans une place de calcul lourd : un appel arrêté par une limite n'a rien écrit.

## Fusion avec la branche sur la solidité des cartes
- Un seul nettoyage des dossiers temporaires, celui de `map-format` ; `trim` ignore `.part-*`.
- `map_catalog` montre une carte illisible avec son problème.
- L'aide liste `LOCKED` et `OVERRIDE_CONFLICT`.

## Jonction avec l'étape 3
- Les trois drones livrés sont compris dans le programme : un agent les nomme, sans donner de fichier. Sans nom, le 5 pouces, et la réponse le dit. `drone-map --drone` accepte aussi ces noms.
- `map_publish` contrôle la carte pour ce drone et refuse un parcours en erreur ; sa commande porte le drone.
- Vol libre : `validated_for` vaut `free_flight`, jamais `course`.
- Règles 1.1.0, sans changer un seuil : une retouche non appliquée est une erreur du rapport ; en vol libre, un portique trop petit ou enterré, ou plusieurs portiques, donnent un avertissement.
- `map_render` rend une seule planche de quatre vues, 3 Mio au plus. Le choix des vues attend un besoin.
