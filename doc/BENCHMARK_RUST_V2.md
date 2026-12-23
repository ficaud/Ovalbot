# OvalBot — mesures Rust V2

Référence : `18ffe0c` (Rust V1, gzip et connexions réutilisables déjà disponibles).
Branche : `experiment/rust-optimized-v2`. Les achats restent séquentiels.
Chaque cycle recrée la session boutique, avec des identifiants fictifs.

## Résultats

Linux aarch64, Rust 1.100.0, mode release. Médianes en millisecondes,
V1 → V2. La réduction est calculée sur la durée du cycle entier.

| Délai par réponse | Cycles/version | Scan | Détection → panier | Cycle entier | Réduction |
|---:|---:|---:|---:|---:|---:|
| 0 ms | 100 | 4,73 → 2,95 | 8,87 → 2,75 | 13,60 → 5,77 | 57,6 % |
| 10 ms | 100 | 91,92 → 46,56 | 94,67 → 85,37 | 187,00 → 132,16 | 29,3 % |
| 50 ms | 10 | 337,89 → 169,71 | 346,05 → 336,36 | 685,25 → 501,35 | 26,8 % |
| 100 ms | 5 | 642,55 → 321,62 | 647,22 → 633,81 | 1 292,45 → 958,68 | 25,8 % |
| 200 ms | 5 | 1 234,82 → 619,98 | 1 249,31 → 1 234,75 | 2 481,69 → 1 855,20 | 25,2 % |

Le scan prend environ moitié moins de temps avec latence. Le bénéfice dépend
de la position du match : ici le billet apparaît sur la dernière page.
À 50 ms, la V2 économise environ 184 ms sur le cycle et 10 ms après détection.
Les six requêtes authentifiées restent séquentielles. À 200 ms, le gain
après détection tombe à 1,2 %. Les médianes par étape ne sont pas additives.

| Étape, sans délai ajouté | p50 V1 → V2 (ms) | p95 V1 → V2 (ms) |
|---|---:|---:|
| Insertion de 1 000 offres | 15,857 → 3,661 | 18,207 → 6,136 |
| Enregistrement de 3 places et matching | 6,179 → 1,042 | 6,661 → 1,681 |
| Authentification | 0,438 → 0,589 | 0,728 → 1,163 |
| Rafraîchissement et ajout | 2,239 → 1,126 | 2,562 → 1,577 |
| Cycle | 13,604 → 5,770 | 15,122 → 8,740 |

À 10 ms, le p95 du cycle passe de 194,79 à 137,40 ms et son p99 de
196,32 à 138,46 ms. CPU cumulé : 4,281 → 3,197 s ; pic RSS :
24 256 → 26 148 Kio (+7,8 %). Les profils de 5 ou 10 cycles ne permettent
pas d’estimer les percentiles élevés. Voir les [mesures brutes](pipeline-v2.txt).

Ces chiffres proviennent de la deuxième série, sans compilation simultanée.
Le test de DOM par blocs a brièvement partagé la machine au démarrage.
Dans la première série, à 50 ms, le cycle passait de 649 à 480 ms (−26 %)
et la détection → panier de 327 à 320 ms. L’écart absolu varie avec la
charge. L’authentification n’a pas montré de gain reproductible.

## Protocole

Le banc utilise un serveur Axum sur `127.0.0.1` et les captures HTML de
l’accueil et de la revente rugby. Il rejoue l’ordonnancement des lectures
sur un registre stable : accueil et cinq lectures de la même page de trois
places, dont seule la dernière déclenche un achat. Il appelle les vrais
parsers, `record_offers`, `plan_checkouts_with_fresh`, `ShopSession::login`
et `add_pack`. Il vérifie les 31 cartes, les trois nouvelles places, un seul
plan pour le pack 33850 et le verdict AJAX positif du serveur local.

SQLite en mémoire, une connexion, migrations propres à chaque version,
200 demandes Single et 1 000 offres historiques non attribuées sur ce match.
L’insertion de 1 000 offres est chronométrée séparément sur 30 matchs.
Le serveur ajoute le délai demandé à chaque réponse, y compris aux quatre
requêtes de connexion, au rafraîchissement et au POST d’ajout. Le temps
« détection → panier » commence après le parsing de la dernière page.

Les mesures excluent la veille entre scans, le registre des liens, les
écritures des quatre premières pages, le coffre, la confirmation locale
de réservation et les alertes. Le banc reproduit la planification par
paires, sans lancer la boucle de production. Pas de TLS, de file d’attente
ni de concurrence externe sur le stock. Le délai simulé et la charge
synthétique ne permettent pas de prédire un taux de réservation.

## Reproduction

Depuis la racine de la V2, avec un chemin libre pour la référence et
les dépendances Cargo déjà disponibles :

```sh
git worktree add --detach ../ovalbot-v2-base 18ffe0c
mkdir -p ../ovalbot-v2-base/examples
cp examples/pipeline.rs ../ovalbot-v2-base/examples/
(cd ../ovalbot-v2-base && cargo build --locked --offline --release --example pipeline)
cargo build --locked --offline --release --example pipeline
python3 benchmarks/pipeline.py ../ovalbot-v2-base
cargo run --locked --offline --release -p parser --example chunk_bench
```

Le script Linux exécute les versions successivement. Les colonnes des
étapes donnent p50, p95 et p99 en ms au rang supérieur. Le CPU et le pic
mémoire couvrent le processus entier, préparation et serveur local compris.

## Changements et compromis

| Commit | Objet |
|---|---|
| `667f0a5` | POST : 5 s pour établir la connexion, 30 s au total, sans nouvelle tentative automatique après timeout |
| `e432dd8` | Un DOM de revente pour le contrôle du pack, Drupal et le slider ; conservation du HTML brut BigPipe |
| `5112600` | Lots de 100 offres, transaction unique, dédoublonnage et ordre de première apparition |
| `3115659` | Migration 0021 : deux index partiels, sur les acheteurs en attente et les places attribuées |
| `5f8be0a` | Deux lectures anonymes au maximum, écritures et achats ordonnés |
| `7a504b6` | Découverte en parallèle de la première lecture connue, avec revalidation du registre |
| `45582f4` | Emprunt du texte Drupal et réutilisation du sélecteur de prix |
| `82e28c1` | Expérience de parsing incrémental |
| `ef4705a` | Banc comparatif du parcours jusqu’au panier |

`EXPLAIN QUERY PLAN` montre que le compte corrélé des places utilise
`claims_by_buyer` sur `(match_id, claimed_by)` et que `pending_buyers`
supprime le tri temporaire. Le coût de maintenance de ces index dépend
des changements de statut et des réservations. Un timeout borne l’attente ;
le serveur peut avoir appliqué un ajout avant la perte de la réponse.

La découverte garde sa cadence et partage un point de synchronisation avec
la première lecture : un accueil lent peut encore retarder les décisions.
Un changement de lien peut rendre une lecture inutile. Après une file
d’attente, les lectures restantes du cycle passent en série ; après un
HTTP 429, aucune nouvelle lecture anonyme n’est programmée pour ce cycle.
Les requêtes déjà parties peuvent finir. Les sessions authentifiées restent
isolées et leur transport est inchangé.

## Parsing incrémental

`chunk_bench` compare sur 100 passages la construction et la destruction
du DOM actuel à `html5ever` alimenté par blocs UTF-8. Il vérifie l’égalité
des documents sérialisés. Les octets sont déjà en mémoire ; le test ne
mesure pas le chevauchement éventuel avec le téléchargement. Les deux
méthodes conservent l’arbre complet.

| Capture | Document entier, p50 | Blocs 4 Kio | Blocs 16 Kio |
|---|---:|---:|---:|
| Accueil | 813 µs | 862 µs | 846 µs |
| Revente rugby | 622 µs | 683 µs | 682 µs |
| Revente basket | 595 µs | 624 µs | 616 µs |

La variante incrémentale reste un exemple de développement. Le coût du
décodage ne justifie pas à lui seul de modifier les callbacks curl. Ces
petits écarts peuvent varier avec la charge de la machine. Un deuxième
passage donne 845 → 835 µs sur l’accueil à 16 Kio, mais les deux pages
de revente restent plus lentes (611 → 641 et 587 → 623 µs).
