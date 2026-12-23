# OvalBot — parsing et matching Rust, 23 décembre 2026

Référence `2e92e9aecc7f755d8593d7311cf8f06d12e7022c` (1.1.2),
branche `experiment/rust-optimized`. Linux ARM64, CPU Apple, Rust 1.100.0,
profil Cargo `release`. Aucune dépendance à Blood.

## Résultats

Temps en **microsecondes** pour une page ou une vague. Chaque colonne donne
la médiane du percentile correspondant sur trois exécutions du même binaire.

| Entrée | Avant p50 | Après p50 | Avant p95 | Après p95 | Avant p99 | Après p99 |
|---|---:|---:|---:|---:|---:|---:|
| Basket, 3 places | 633,63 | 628,88 | 716,88 | 697,21 | 760,46 | 741,63 |
| Rugby, 3 places | 658,46 | 646,50 | 702,04 | 694,92 | 724,04 | 715,46 |
| Page épuisée | 416,25 | 416,54 | 444,83 | 444,63 | 453,92 | 456,58 |
| Page synthétique, 1 000 places | 2 960,21 | 1 430,29 | 3 143,38 | 1 524,04 | 3 233,88 | 1 582,08 |
| 3 demandes, 3 places | 0,680 | 0,461 | 0,709 | 0,489 | 0,728 | 0,503 |
| 100 demandes, 88 places | 155,17 | 24,04 | 171,00 | 27,33 | 190,21 | 30,38 |
| 1 000 demandes, 88 places | 690,42 | 118,92 | 725,46 | 133,38 | 747,00 | 141,33 |
| 10 000 demandes, 88 places | 6 170,96 | 1 026,33 | 6 394,46 | 1 083,63 | 6 464,21 | 1 096,92 |

Le gain médian sur les deux captures avec billets est de 5 à 12 µs. La page
épuisée est stable. Les sélecteurs sont réutilisés et les libellés simples
évitent un DOM par place. Le jeu synthétique répète ce format favorable ;
les balises imbriquées et entités inconnues passent toujours par `scraper`.
La machine est partagée : sur une des trois séries synthétiques, le p99 après
refonte est monté à 3 378 µs contre 3 198 µs avant refonte.

Le matching regroupe les packs une seule fois par vague. Prix, fraîcheur,
éligibilité Duo et tarif Pelouse sont calculés avant les demandes. Le retrait
d'un pack conserve l'ordre des autres et actualise le prix minimum affiché.
Sur les grandes vagues, le coût médian est divisé par 5,8 à 6,5. L'offre
reste fixe (48 packs, 88 places), donc beaucoup de demandes sont refusées.
Sur la petite vague, l'économie absolue est de 0,22 µs.

## Protocole et reproduction

Depuis la racine, avec Python 3, Git et le commit de référence disponible :

```sh
cargo fetch --locked
python3 benchmarks/engines.py
target/release/engines
target/release/engines
```

Le script compile côte à côte les fonctions privées extraites de Git et celles
du répertoire courant dans un projet Cargo temporaire. Il dépend des marqueurs
de sections des fichiers source. Chaque exécution alterne l'ordre des variantes,
écarte 10 mesures de chauffe et conserve 100 mesures. Le cas à trois demandes
utilise la moyenne de 1 000 appels par mesure. Les autres cas utilisent un appel.

- Parsing : HTML décompressé en mémoire jusqu'au `Vec<Seat>`, destruction
  comprise. Vérification des champs des billets et des identifiants de packs
  indépendamment de l'ordre des tables de hachage.
- Matching : index de fraîcheur, tri, préparation, sélection, clonage des places
  et motifs de refus inclus. Comparaison des résultats ordonnés et des chaînes
  de diagnostic sur 100 vagues déterministes et les quatre scénarios mesurés.
  Aucune divergence observée. Le banc conserve tous les résultats jusqu'à la
  fin de la vague pour les deux versions.
- Hors mesure : requêtes SQL, exclusion des packs déjà réclamés, journalisation
  externe, réseau et panier. Ces chiffres ne prédisent pas le délai de réservation
  sur le serveur de production.

## Réseau et parsing

Le client anonyme de la boucle garde les connexions et les caches DNS et TLS
de curl. Seules les options de requête sont réinitialisées. Aucun cache de
contenu : chaque passage relit les pages dans le même ordre. Aucun partage avec
les sessions de panier. Une réponse qui dépasse 16 Mio après décompression
est traitée comme une erreur de récupération.

```sh
NO_PROXY=127.0.0.1 no_proxy=127.0.0.1 cargo run --release --locked -p parser --example scan_bench
```

Le banc reproduit le GET de `b270696` et compare le nouveau client avec le
même parser pour isoler le transport. Un serveur HTTP/1.1 local rejoue 100
cycles consécutifs, chacun composé de l'accueil (31 cartes), de la revente
rugby et de la revente basket (3 places chacune). Les réponses sont préparées
avant la mesure. On vérifie les nombres de cartes, de places et de connexions.
Temps en **ms par cycle**, ouverture initiale comprise dans la série.

| Comportement du serveur | Connexions avant → après | p50 avant → après | p95 avant → après |
|---|---:|---:|---:|
| Persistant, HTML brut | 300 → 1 | 2,274 → 2,247 | 2,456 → 2,325 |
| Persistant, gzip disponible | 300 → 1 | 2,288 → 2,493 | 2,381 → 2,590 |
| Fermeture après chaque page, gzip | 300 → 300 | 2,268 → 2,519 | 2,424 → 2,608 |
| Fermeture après chaque cycle, gzip, délai simulé | 300 → 100 | 42,046 → 16,763 | 45,249 → 17,652 |
| Persistant, gzip, délai simulé | 300 → 1 | 41,739 → 2,480 | 44,249 → 4,133 |

Avec gzip sur connexion persistante, les réponses HTTP passent de 244 108
à 43 286 octets par cycle (−82,3 %, en-têtes inclus). Sur la boucle locale
sans délai, la décompression coûte environ 0,2 ms de plus par cycle.

Le délai simulé est une pause de 10 ms demandée au serveur à chaque nouvelle
connexion. L'ordonnanceur peut la prolonger. Dans le dernier scénario, le
premier cycle optimisé prend 19,707 ms, puis les cycles réutilisent la connexion.
Une vraie billetterie peut fermer la connexion entre deux scans espacés de
60 secondes. Ce banc ne mesure ni son comportement, ni le DNS, ni TLS, ni les
attentes réseau réelles. Vérifier `scan GET` et `scan parse` avec `parser=debug`
pour connaître les gains sur l'hôte de déploiement.
