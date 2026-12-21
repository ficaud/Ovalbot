## Liste retenue

- [x] FIX-01 — fix(compose): forward quiet hours configuration
- [x] FIX-02 — fix(admin): promote only after deleting an active account
- [x] FIX-03 — fix(calendar): preserve cached events on empty synchronization
- [x] FIX-04 — fix(mailer): render interrupted cart alerts correctly
- [x] FIX-05 — fix(home): clarify retry instructions after checkout failure
- [x] FIX-06 — test(purchases): verify atomic rollback on second ticket failure
- [x] FIX-07 — test(checkout): cover unknown cart verdict handling
- [x] FIX-08 — perf(checkout): log shop login duration
- [x] FIX-09 — perf(parser): measure cart refresh and submission durations
- [x] FIX-10 — fix(checkout): distinguish unknown cart verdicts in logs
- [x] FIX-11 — docs(terms): describe automatic cart additions and manual payment
- [x] FIX-12 — docs(privacy): document shop credential storage and usage

### 2026-12-21 — OB-12, alertes panier persistantes

Migration 0020. Chaque réservation et ses alertes privées sont enregistrées
dans la même transaction. Le scanner reprend les canaux en attente au redémarrage,
regroupe les packs par vague et écarte les places payées, libérées ou expirées.
Sans canal privé configuré, la demande reste en attente et l’accueil le signale.
Un accusé perdu peut produire un doublon. Le miroir et les échecs sans réservation
restent sans garantie de reprise. OB-03 est abandonné. OB-06 reste ouvert.

Tests locaux après OB-12 : 484 réussites, un test ignoré. Reprise du worker
avec Telegram en échec, email accepté, paiement et expiration simulés.

## Décisions prises selon la liste retenue

Vague 2 du 21 décembre 2026. Conserver le matching, les 20 minutes par pack,
la reprise actuelle et les files en mémoire. Le verdict inconnu reste à
réconcilier avant tout élargissement des tentatives automatiques.
