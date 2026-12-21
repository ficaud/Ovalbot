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

## Décisions prises selon la liste retenue

Vague 2 du 21 décembre 2026. Conserver le matching, les 20 minutes par pack,
la reprise actuelle et les files en mémoire. Le verdict inconnu reste à
réconcilier avant tout élargissement des tentatives automatiques.
