# AGENTS.md — OvalBot

Development notes kept up to date by the agent as work progresses.

## Journal

### 2026-12-29 — Identité Git Busyport

Le wrapper monte `~/.config/busyport` en lecture seule pour les tags Busyport.
Le hook `onstart` de `rust-v2.3.1` charge l’identité et les réglages de signature
du Mac dans un conteneur jetable. Le conteneur de travail reste à recréer.

### 2026-12-25 — Image de build Busyport Rust

Le stage `builder` du `Dockerfile` de production utilise désormais
`ghcr.io/busymoood/docker-ide:rust` (dernière image publiée) au lieu de
`rust:1.100-slim`. Passage explicite en `root` pour installer `pkg-config`,
`libsqlite3-dev`, `libcurl4-openssl-dev` et `libssl-dev` sur la base Ubuntu
24.04 de l'image. Le stage frontend et le runtime `debian:trixie-slim` restent
inchangés. `docker build` complet vérifié : les deux binaires et le frontend
sont construits et l'image de test est produite.

### 2026-12-23 — Optimisations Rust V2

Branche `experiment/rust-optimized-v2` depuis `18ffe0c`. POST bornés, DOM
partagé au checkout, lots de 100 offres, migration 0021, deux lectures
anonymes avec revalidation de la première et réglages Drupal empruntés.
495 tests réussis, un ignoré avec `-j1`. Banc local et limites dans
`doc/BENCHMARK_RUST_V2.md`. Le parsing incrémental reste expérimental.

### 2026-12-23 — Connexions du scanner et compression

Sur `experiment/rust-optimized`, le scanner réutilise son client curl anonyme
et demande gzip. Plafond de 16 Mio décodés. Tests de connexion persistante,
redirection, file d'attente et reprise après dépassement : 489 tests réussis,
un ignoré. Banc local `scan_bench` documenté dans `doc/BENCHMARK_RUST.md`.

### 2026-12-23 — Refonte Rust du parser et du matching

Branche `experiment/rust-optimized`. Sélecteurs partagés et lecture directe
des libellés simples avec repli HTML. Packs et critères calculés par vague.
Comparaison au commit `2e92e9a` dans `doc/BENCHMARK_RUST.md` : 486 tests
réussis, un ignoré, aucune divergence dans les cas mesurés.

### 2026-12-21 — OB-12, alertes panier persistantes

Migration 0020. Chaque réservation et ses alertes privées sont enregistrées
dans la même transaction. Le scanner reprend les canaux en attente au redémarrage,
regroupe les packs par vague et écarte les places payées, libérées ou expirées.
Sans canal privé configuré, la demande reste en attente et l’accueil le signale.
Un accusé perdu peut produire un doublon. Le miroir et les échecs sans réservation
restent sans garantie de reprise. OB-03 est abandonné. OB-06 reste ouvert.

Tests locaux après OB-12 : 484 réussites, un test ignoré. Reprise du worker
avec Telegram en échec, email accepté, paiement et expiration simulés.

### 2026-12-21 — Stabilisation du panier et du calendrier

- Compose transmet les heures silencieuses. La suppression d’un compte en attente
  ne provoque plus de promotion. Un calendrier vide conserve le cache précédent.
- Messages d’échec et pages d’information révisés. Durées de connexion, de
  rafraîchissement et d’envoi journalisées. Un verdict inconnu interrompt
  toujours la vague sans attribution ni changement des règles de reprise.
- Tests SQLite sur le second billet et simulation d’un verdict inconnu.
  Détail des douze commits dans `doc/FIXES-TODO.md`.

### 2026-12-21 — Makefile et preview Rust de Busyport

- `make dev` démarre le devcontainer puis ouvre Zsh. `make up` et `make shell`
  permettent de séparer les deux étapes. `make rebuild` (alias `make dev-update`)
  récupère la base configurée et recrée le conteneur sans cache.
- `.env.devbox` local : `ghcr.io/busymoood/docker-ide:preview-rust`, tag mobile
  publié depuis `dev/jfi`. Ubuntu 24.04 reste la base par défaut et celle de la CI.

### 2026-12-18 — Busyport Rust sur dev/jfi

- `.env.devbox` local : `ghcr.io/busymoood/docker-ide:rust-dev-jfi`.
  Le Dockerfile réutilise rustup et les chemins Cargo de Busyport. Le label
  de l’image fournit les volumes `devbox-rust-*`, y compris celui de LazyVim.
- Builds Busyport et Ubuntu 24.04 validés avec rust-analyzer 1.100.0.
  Dans le devcontainer recréé, LazyVim résout `db::connect` depuis `src/main.rs`
  vers `src/common/db.rs`. Docker répond après le démarrage malgré l’avertissement
  initial du hook sur le socket.

### 2026-12-12 — CI : fichier `.ai.env` facultatif

- `devbox-up.sh` transmet le chemin absolu de `.ai.env` uniquement si ce
  fichier existe à la racine du clone. En CI, Docker reçoit seulement
  `--env=DEEPSEEK_API_KEY`, sans dépendance au chemin du poste local.

### 2026-12-12 — Intégration des 18 correctifs sur dev/jfi

- Migrations 0018/0019 : confirmation par pack, échéance de 20 minutes,
  identité de demande renouvelée sur modification effective. Verrou local
  par utilisateur et match pendant l’ajout ; un seul processus de bot.
- OB-10 : deux files mémoire de 64 événements, sans persistance. Test de
  deux commandes avec transport bloqué et vérification des deux envois.
- Chrome avec API simulée : erreur et reprise, expiration de session,
  réponses désordonnées et passage à accepted/failed à la réouverture.
  Scénarios reproductibles dans `frontend/tests/home.md`.

### 2026-12-12 — OB-01 : dates de revente à cheval sur deux années

- `SEASON_START` pilote l’URL LNR et les dates de revente sans année
  (juillet à juin). Sans horaire, le lien reste actif jusqu’à la fin du
  dernier jour annoncé à Paris. Tests à date fixe dans le parser et SQLite.

### 2026-12-11 — Devcontainer : mise à jour du SDK Busyport et AI Actions

- `dev-jfi` contient `busyport-ai` et le label complet sur GHCR en amd64 et
  arm64 ; `latest` et `main` inspectés n'incluent pas encore `busyport-ai`.
- `scripts/devbox-up.sh --pull-base` récupère le tag configuré avant de lancer
  le CLI. La base Ubuntu 24.04 de la CI reste inchangée.
- Le devcontainer transmet la clé DeepSeek facultative depuis l'environnement
  hôte ou `.env.devbox`. Le README et le fichier exemple décrivent ce parcours.

### 2026-12-05 — Devcontainer : bootstrap délégué au label Busyport

- Label complet vérifié sur GHCR pour `linux/amd64` et `linux/arm64` avec
  `ghcr.io/busymoood/docker-ide:dev-jfi` ; le tag `latest` inspecté ne
  déclare encore que `remoteUser`. Le tag `dev-jfi` en cache local avait
  lui aussi l'ancien label ; vérification de la version publiée par digest.
- OvalBot retire son `postStartCommand` et `containerEnv.SSH_AUTH_SOCK` :
  le SDK doit désormais les fournir via son label. Le README et
  `.env.devbox.example` indiquent le prérequis sans imposer de tag.
- `remoteUser`, le volume `devbox-home`, `/workspace` et les ports 3000/5173
  restent déclarés par le projet. La CI garde sa base Ubuntu 24.04.
- `devcontainer read-configuration --include-merged-configuration` : aucun hook
  ni socket SSH sur Ubuntu ; avec Busyport, un seul hook, le socket SSH et
  les trois montages attendus.
- Démarrage testé dans des conteneurs jetables Ubuntu 24.04 et Busyport :
  utilisateur `dev`, espace de travail `/workspace`, Cargo 1.100.0, Node 24,
  SQLite et publication des deux ports sur des ports hôte temporaires.
  `ssh-add -l` réussit après le démarrage de Busyport.

### 2026-12-05 — Devcontainer : base Ubuntu pour la CI, SDK Busyport en surcouche

- Contexte : Busyport (ex-`dotfiles-docker`) a renommé son image en
  `ghcr.io/busymoood/docker-ide` et l'a rendue auto-descriptive (label
  `devcontainer.metadata` : `remoteUser`, volumes d'état, socket Docker,
  `SSH_AUTH_SOCK`, `postStartCommand`). Réserve : le `latest` publié ne porte
  encore que `[{"remoteUser":"dev"}]` — la branche locale busyport `dev/jfi`
  (label complet) n'est pas encore mergée/poussée sur GHCR.
- Décisions (utilisateur) : la CI doit rester sur une base **Ubuntu 24.04 sans
  SDK** (aucune dépendance à l'image perso) ; le développeur peut choisir le SDK
  Busyport en surcouche via `.env.devbox` + `scripts/devbox-up.sh`. On garde donc
  le double chemin (ARG `DEVBOX_BASE_IMAGE`), et les déclarations du projet
  (`remoteUser`, `mounts`, `containerEnv`, `postStartCommand`) restent dans
  `devcontainer.json` : indispensables sur Ubuntu, fusionnées avec le label
  Busyport ensuite (mounts par cible, `containerEnv` dernier gagne, les deux
  `postStartCommand` tournent — idempotents).
- `.devcontainer/Dockerfile` : commentaires seuls (deux bases décrites, paquets
  déjà fournis par l'image SDK et requis sur Ubuntu, `dev` créé seulement si
  absent, `USER dev` justifié pour les deux bases). Aucun changement fonctionnel.
- `.devcontainer/devcontainer.json` : commentaires seuls (sélection de base,
  fusion avec le label, socket SSH, volume `devbox-home` partagé).
- `.env.devbox.example` : placeholder bidon (`exmaple-personal-image`) remplacé
  par `ghcr.io/busymoood/docker-ide:latest` (commenté), rôle de la surcouche et
  caveats (socket Docker root-équivalent, `latest` mobile → épingler un tag).
- `scripts/devbox-up.sh` : en-tête aligné (SDK optionnel, défaut Ubuntu = CI).
- `ci.yml` : commentaire corrigé (« CI sur Ubuntu pur, sans image perso »),
  `env: DEVBOX_BASE_IMAGE: ubuntu:24.04` inchangé.
- Docs : README (section dev container réécrite : deux chemins, démarrage,
  ports, mise à jour, caveats) ; `doc/specs/cdc.md` (table outils, suppression de
  la ligne obsolète `ovalbot-devenv`/`my-env`) ; CHANGELOG `[Unreleased] /
  Changed`.
- Vérifié ici : `bash -n scripts/devbox-up.sh` ; wrapper testé avec un faux
  `devcontainer` (sans `.env.devbox` → `ubuntu:24.04` ; avec `.env.devbox` →
  `ghcr.io/busymoood/docker-ide:v1.0.0`, arguments transmis) ; JSONC de
  `devcontainer.json` parsé ; `ci.yml` parsé (js-yaml). Docker et le CLI
  devcontainer sont présents mais `devcontainer up` n'a pas été lancé (ne pas
  recréer le conteneur de dev du mainteneur pendant la session).
- À vérifier côté Mac : `./scripts/devbox-up.sh --remove-existing-container`
  sans puis avec `.env.devbox` (ports 3000/5173, `cargo --version`,
  `node --version`, `sqlite3`, et `nvim`/`lazygit` uniquement avec le SDK) ;
  après publication du label complet busyport,
  `devcontainer up --include-merged-configuration` puis suppression éventuelle
  des propriétés dupliquées. Run `workflow_dispatch` de la CI (5 jobs sur
  Ubuntu). Aucun code Rust/frontend touché.

### 2026-11-21 — Image de base du devcontainer configurable via `.env.devbox`

- Objectif : ne plus coder en dur `FROM ghcr.io/busymoood/dotfiles-docker:main`
  dans `.devcontainer/Dockerfile` (un simple clone récupérait les dotfiles perso).
  Décisions utilisateur : défaut Ubuntu 24.04 rendu autonome, image perso dans
  `.env.devbox` via un wrapper, CI conservant l'image perso.
- Deux contraintes vérifiées dans le code du CLI devcontainer : (1) le `.env`
  n'est auto-chargé que pour les devcontainers `docker compose`
  (`devContainersSpecCLI.ts`), pas pour un build Dockerfile — d'où le wrapper
  `scripts/devbox-up.sh` qui source `.env.devbox` puis exporte la variable ;
  (2) `${localEnv:VAR:défaut}` coupe au premier `:` (`variableSubstitution.ts` :
  `split(':')` puis `args[1]`) — donc `ubuntu` sans tag dans `devcontainer.json`
  et `ubuntu:24.04` épinglé dans le wrapper.
- `.devcontainer/Dockerfile` : `ARG DEVBOX_BASE_IMAGE=ubuntu:24.04` +
  `FROM ${DEVBOX_BASE_IMAGE}` ; ajout des basics que l'image perso fournissait
  (zsh, git, curl, ca-certificates, openssh-client, socat, build-essential) ;
  création idempotente de `dev` (`id -u dev || useradd -m -s /bin/zsh dev`) avant
  le bloc `rustlang`, pour que `usermod`/`USER dev` marchent sur les deux images.
- `.devcontainer/devcontainer.json` : `build.args.DEVBOX_BASE_IMAGE` et
  `postStartCommand` protégé par `command -v`, pour que `onstart` /
  `devbox-agent-relay` ne tournent que sur l'image perso.
- `scripts/devbox-up.sh` réintroduit (mais `.env.devbox` y est **optionnel**,
  contrairement à l'ancienne version) + `.env.devbox.example` ; `.gitignore` et
  `.dockerignore` ignorent `.env.devbox`.
- `ci.yml` : `env: DEVBOX_BASE_IMAGE: ghcr.io/busymoood/dotfiles-docker:main`
  global (les 5 jobs sont inchangés) — CI aussi rapide qu'avant, le défaut Ubuntu
  restant le chemin contributeur.
- Docs : README (section Dev container), `doc/specs/cdc.md`, CHANGELOG
  `[Unreleased] / Added`, ce journal.
- Vérifié localement : JSONC parsé (`build.args`, `appPort`, `postStartCommand`),
  `ci.yml` parsé (js-yaml : env global + 5 jobs), `bash -n` du wrapper, et test du
  wrapper avec un faux binaire `devcontainer` — défaut `ubuntu:24.04` sans fichier,
  image perso quand `.env.devbox` la définit, arguments `--remove-existing-container`
  / `--build-no-cache` transmis.
- Non vérifié ici : build réel du devcontainer (CLI devcontainer et docker absents
  de cet environnement). À faire côté Mac : `./scripts/devbox-up.sh
  --remove-existing-container` sans puis avec `.env.devbox` (ports 3000/5173,
  `cargo --version`, `node --version`), et un run `workflow_dispatch` de la CI.
  Aucun code Rust/frontend touché.

### 2026-11-21 — Ports du devcontainer : `appPort` pour le CLI, pas `forwardPorts`

- Constats : le conteneur créé par `devcontainer up` portait bien les labels
  `devcontainer.metadata` avec `forwardPorts: [3000, 5173]`, mais `docker ps`
  affichait une colonne Ports vide et `curl 127.0.0.1:3000/api/version`
  échouait depuis macOS. PID 1 = la boucle `sleep` du helper, image
  `vsc-ovalbot-…`, `binds=[]` — aucun `-p` appliqué.
- Cause : le refactor staged avait remplacé `appPort` par `forwardPorts` dans
  `.devcontainer/devcontainer.json` (et README). Le CLI `devcontainer up` ne
  publie que `appPort` (équivalent de `docker -p`) ; `forwardPorts` est géré par
  les clients éditeur (VS Code) uniquement. L'ancien commentaire du fichier
  avait raison. Le script `scripts/devbox-up.sh` supprimé dans le même refactor
  n'était pas en cause : il ne faisait que sourcer `.env.devbox` avant le CLI.
- Correctif : `appPort: [3000, 5173]` ajouté (avec `forwardPorts` conservé pour
  VS Code) dans `devcontainer.json`, commentaire et README alignés. Aucune
  migration, aucun changement de code.
- À vérifier côté Mac : `devcontainer up --workspace-folder . --remove-existing-container`
  puis `docker ps` doit montrer `127.0.0.1:3000->3000/tcp, 127.0.0.1:5173->5173/tcp`,
  et lancer les serveurs dans le conteneur (`cargo run --bin ovalbot`,
  `cd frontend && npm run dev`) — rien n'écoutait sur ces ports pendant le diagnostic.

### 2026-11-20 — Second blocage : le verdict AJAX `rejected` reste à identifier

- Retour après correctif : l'ordre est bon (achat `elapsed_ms=4457` puis
  alertes `elapsed_ms=277`, `broadcast=true`), mais le pack Duo 36285 est
  toujours rejeté avec `error=... (rejected)` 4,4 s après le plan. C'est un
  **second** problème, masqué jusqu'ici par le délai de 2 min : le POST est
  fait mais `pack_added()` ne confirme pas (morceau de réponse AJAX manquant).
- `bot/parser/.../checkout.rs` : `CheckoutError::SeatGone` porte désormais un
  `String` (au lieu de `&'static str`) ; le motif `rejected` embarque
  `verdict_diagnostic()` = `bytes`, présence de l'id du pack, des 3 marqueurs,
  et un extrait de 240 caractères sur une seule ligne. Objectif : que la prochaine
  occurrence s'explique directement dans le log `ovalbot` (`error = %e`), sans
  avoir à positionner `CHECKOUT_DUMP_DIR`. Le dump complet reste disponible.
- Tests : 4 assertions parser adaptées, dont 2 qui vérifient la présence du
  `snippet` dans le message ; nouveau test unitaire `verdict_diagnostic_fingerprints_the_response`.
- Verified : `cargo fmt --check`, `cargo clippy --workspace --all-targets -D
  warnings`, `cargo doc --no-deps` (0 warning), `cargo test --workspace --jobs 2`
  (parser 80, toutes suites vertes).
- Retour 2026-11-21 22:21 (pack 36310, Duo 14/16 Rang K à 44 €) : le fingerprint
  montre `bytes=2094 pack_id=true` mais **aucun** des 3 marqueurs, et un début
  de réponse `{"command":"settings",…}` — structure différente de la capture
  de succès du 01/11 (qui commençait par `update_build_id` et finissait par
  `refreshCartTimeout`). Le snippet de 240 caractères était noyé dans le blob
  `ajaxPageState.libraries`, inexploitable.
- `verdict_diagnostic()` enrichi : parsing de la réponse comme tableau de
  commandes Drupal → `commands=[settings,update_build_id,alert,…]` +
  `detail=` avec la charge utile courte des commandes utiles (`alert`,
  `insert`/`replaceWith` avec sélecteur, `redrawListingRow`, `update_build_id`),
  en sautant le blob `settings`. Repli `commands=<not-json> snippet=…` si la
  réponse n'est pas du JSON (redirect/HTML). Deux tests unitaires dédiés.
- Verified : `cargo fmt --check`, `cargo clippy --workspace --all-targets -D
  warnings`, `cargo doc --no-deps` (0 warning), `cargo test --workspace --jobs 2`
  (parser 81 tests, toutes suites vertes).
- Retour 2026-11-22 09:07 (pack 36312, Duo 10/12 Rang H à 38,50 €) :
  `commands=[settings,add_css,add_js,openDialog,setResalePackUnavailable]`.
  **Verdict tranché** : le site renvoie une commande Drupal maison
  `setResalePackUnavailable` + `openDialog` → rejet serveur réel, pas un faux
  négatif de `pack_added()`. Le pack est réellement indisponible au moment du
  POST (~4,4 s après la détection). La cause restante est la **course** :
  login (~2-3 s) + refetch page + POST laisse le temps à un autre acheteur de
  prendre le pack. `pack_added()` est correct et n'est pas à modifier.
- `verdict_diagnostic()` capture désormais aussi les charges de `openDialog` et
  `setResalePackUnavailable` (les commandes maison qui portent le message et le
  motif du refus). Test unitaire adapté.
- Verified : `cargo fmt --check`, `cargo clippy --workspace --all-targets -D
  warnings`, `cargo test --workspace --jobs 2` (parser 81, tout vert).
- Reste ouvert (la vraie piste) : réduire la fenêtre de course — session
  boutique **chaude** réutilisée par utilisateur au lieu d'un login complet à
  chaque vague (déjà identifié le 2026-11-01 : ~6 s → ~1,5 s), ou déclencher le
  checkout avant même d'enregistrer/alerter. À cadrer avec l'utilisateur avant
  implémentation (changement d'architecture : cache de sessions dans AppState
  ou dans `RealCartShop`, avec invalidation sur erreur).

### 2026-11-19 — Priorité à l'achat : plus de blocage par le miroir Telegram

- Constat (logs fournis) : places Duo fraîches du pack 36272 détectées à
  21:32:44, mail envoyé à 21:32:45, puis **120,075 s** d'attente avant le
  `504 Gateway Timeout` du miroir broadcast (21:34:45). Le plan Duo n'était
  calculé que 4 ms après le retour du miroir, et l'`add_pack` à 21:34:50 →
  `SeatGone` → `resale churn`. Le bot n'avait pas échoué sur le matching Duo
  (les 2 tickets étaient bien `fresh`, même bloc/rang et parité identique) :
  il avait tenté l'ajout ~2 min trop tard. Le `reqwest::Client::new()` sans
  timeout laissait un 504 bloquer tout le pipeline séquentiel.
- `src/services/bot/mod.rs` : dans `poll_one`, la phase d'achat
  (`plan_checkouts_with_fresh` + `execute_plans`) est exécutée **avant**
  `notify_new_seats`; l'alerte est construite et envoyée après. En-tête de
  module et commentaires alignés. Logs de durée ajoutés : `poll: purchase
  phase before alerts` / `poll: purchase phase done` (elapsed_ms) et
  `poll: target done` (elapsed_ms global par cible).
- `src/services/channels/telegram.rs` : `http_client()` centralise un
  `reqwest::Client` avec `timeout(5s)` + `connect_timeout(3s)`, utilisé par
  `new`, `with_base_url` (donc aussi le bot broadcast via
  `RealBroadcastBotFactory`) et `register_webhook`. `post()` logge l'elapsed
  (`warn` au-delà de 1 s, `debug` sinon).
- `src/services/notifications.rs` : `elapsed_ms` ajouté à
  `seats alert processed` et `cart alert processed`, ainsi qu'aux logs du
  miroir (succès **et** échec, avec le champ `error`).
- Diagnostics : `CheckoutError::SeatGone` porte désormais un motif
  (`absent` / `changed` / `rejected`) au lieu d'être un variant unitaire ; le
  log `checkout: pack skipped (resale churn)` inclut `error = %e`, ce qui
  distingue les trois points de rejet du parser sans passer par
  `CHECKOUT_DUMP_DIR`. Les 4 tests parser affirment le motif exact.
- Tests : `tests/telegram.rs` gagne `a_hanging_bot_api_is_bounded_by_the_client_timeout`
  (serveur axum qui ne répond pas → `TelegramError::Http` en < 10 s, la durée
  réelle étant ~5 s). `tests/common` adapté au nouveau variant.
- Verified : `cargo fmt --all`, `cargo clippy --workspace --all-targets -D
  warnings`, `cargo test --workspace --jobs 2` (22 suites, dont parser 79,
  lib 141, telegram 12, routes 65, checkout 20, purchases 26) — tous verts.
  Frontend non touché.
- Reste ouvert (hors périmètre) : libérer les offres après un `SeatGone` pour
  autoriser une replanification sur un scan ultérieur ; découplage total du
  miroir via `tokio::spawn` (le timeout de 5 s suffit à supprimer le délai de
  2 min et conserve un `broadcast` exact dans les logs).

### 2026-11-16 — Bot de diffusion dédié (token fourni par l'admin)

- Objectif (suite du journal précédent) : le miroir ne doit plus utiliser le bot
  principal de l'app mais un **bot dédié** dont l'admin colle le token à côté du
  chat id, depuis le même modal. Choix validés : indépendant de `TELEGRAM_ENABLED`,
  token conservé quand on ne change que le chat, validation au format seulement,
  clé de chiffrement dérivée séparément du même `SECRET_KEY`.
- Migration `0017_add_broadcast_bot_token.sql` : `bot_token_cipher TEXT` sur
  `telegram_broadcast`. Les lignes créées par `0016` n'ont pas de token → le
  miroir reste inactif jusqu'à ce que l'admin en fournisse un.
- `common/crypto.rs` : `SecretKey::for_broadcast_bot` + `from_env_for_broadcast`
  dérivent une clé HKDF dans un domaine distinct (`broadcast-bot-token.v1`) de
  celui du coffre boutique ; `from_passphrase`/`from_env` inchangés (aucune
  rotation, aucun mot de passe boutique à re-saisir). Test de séparation des
  domaines : un cipher de l'un ne se déchiffre pas avec la clé de l'autre.
- `channels/telegram.rs` : `normalize_bot_token` (`<id>:<secret>`, validation
  pure, 2 tests), trait `BroadcastBotFactory` + `RealBroadcastBotFactory`
  (un `TelegramClient` par envoi, injectable dans `AppState` pour les tests),
  `BroadcastTarget.bot_token_cipher`, `broadcast_target` lit la colonne,
  `set_broadcast_target(..., bot_token_cipher)` upsert avec
  `COALESCE(excluded.bot_token_cipher, …)` pour conserver le token existant.
- `routes/notifications.rs` : `PUT` accepte `{chat_id, bot_token}` — token
  chiffré avec `broadcast_bot_key`, obligatoire à la première configuration,
  omis = conservation ; `GET` répond `{chat_id, has_token}` et **ne renvoie
  jamais le token**. Nouveaux `AppError::InvalidTelegramBotToken` (400) et
  `BroadcastBotUnavailable` (503 sans `SECRET_KEY`).
- `services/notifications.rs::mirror_to_broadcast` : déchiffre le token à chaque
  envoi, construit le bot via la fabrique et envoie par **lui** (plus par
  `state.telegram`) ; manque de token/clé, erreur de déchiffrement ou échec
  d'envoi = warn best-effort, sans effet sur les notifications privées.
- Frontend : `TelegramChannelView` (`chat_id`/`has_token`) dans `types.ts`,
  `get/setTelegramChannel` adaptés, champ « Bot token » de type password avec
  placeholder « déjà enregistré — retaper pour changer », Save désactivé sans
  chat ou sans token (existant ou saisi). `svelte-check` 0/0.
- Tests : lib 141 (crypto + 2 normalize token), routes 65 (chiffrement au repos
  et déchiffrement vérifiés, aucun leak dans les réponses, conservation du token
  au changement de chat, IDs/tokens invalides, 503 sans clé, admin-only),
  notifications 17 (le miroir part bien du bot dédié avec le bon token ; le bot
  principal ne reçoit que le message privé ; aucun envoi sans token), telegram 11
  (set/get/effacement + `COALESCE` de conservation). `tests/common` gagne
  `RecordingBotFactory`.
- Docs : README (section « broadcast channel » réécrite : deux bots, token
  chiffré/indépendant de `TELEGRAM_ENABLED`), CHANGELOG `[Unreleased] / Added`,
  ce journal. Aucune env var, aucun changement de config.
- Verified : `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo doc --no-deps` (0 warning), `cargo test --workspace --jobs 2`
  (22 suites, 458 passed / 1 ignored), `npm run check` (0/0), `npm run build`.
- Reste ouvert : vérification du token auprès de `getMe` à la sauvegarde (non
  fait, validation au format seul) et canal par admin plutôt qu'un seul global.

### 2026-11-16 — Canal Telegram « broadcast » configuré par l'admin

- Objectif : permettre à l'administrateur de publier ses alertes dans un canal
  Telegram partagé, depuis le modal « Notification settings » (choix utilisateur :
  saisie manuelle de l'ID, copie **en plus** des notifications privées, pas de
  variable d'environnement, un seul admin pour l'instant). Le canal est un
  **miroir des alertes auxquelles l'admin est abonné** — places en revente,
  calendrier, panier — et non un filtre par type.
- Migration `0016_create_telegram_broadcast.sql` : table à une ligne
  `telegram_broadcast (id CHECK (id=1), chat_id, admin_user_id FK ON DELETE CASCADE,
  updated_at)`. Vider le champ supprime la ligne ; supprimer l'admin désactive le
  canal par la FK.
- `src/services/channels/telegram.rs` : `BroadcastTarget`, `broadcast_target`,
  `set_broadcast_target` (INSERT … ON CONFLICT DO UPDATE, ou DELETE) et la
  fonction pure `normalize_chat_id` (numeric `-?\d{5,}` ou `@username` 5+ caractères,
  trim, vide → `None`) — 2 tests unitaires.
- `src/routes/notifications.rs` + `src/lib.rs` : `GET`/`PUT
  /api/admin/notifications/channel` gardés par `AdminUser` (401/403), 400
  `invalid_telegram_chat_id` (nouveau variant dans `common/error.rs`) sur ID
  malformé, `null`/`""` = effacement. L'ID est stocké avec l'admin qui l'a posé.
- `src/services/notifications.rs` : helper `mirror_to_broadcast(state, recipient_ids,
  text, html)` — un seul envoi par événement, best-effort (DB ou envoi en échec =
  warn, jamais d'impact sur les envois privés), déclenché par la **présence de
  l'admin propriétaire parmi les destinataires**, indépendamment de son toggle
  `notify_telegram` ou de son chat lié. Appelé dans `process_one` (texte brut),
  `notify_new_seats` et `notify_cart_ready` (HTML) ; les logs `seats alert
  processed` / `cart alert processed` gagnent un champ `broadcast`. Les messages
  privés existants sont inchangés.
- Frontend : `getTelegramChannel`/`setTelegramChannel` dans `api.ts`, section
  admin-only « Broadcast channel » dans `NotificationSettingsModal.svelte`
  (propt `isAdmin`, chargement à l'ouverture, Save/Remove, hint sur le format et
  l'ajout du bot au canal), prop passée depuis `+page.svelte`. `svelte-check` 0/0.
- Tests : `tests/telegram.rs` → 11 (set/get/replace/clear + cascade FK) ;
  `tests/routes.rs` → 62 (admin set/clear avec vérification du propriétaire,
  401/403, IDs invalides) ; `tests/notifications.rs` → 16 (miroir calendrier en
  plus du privé, pas de miroir pour les alertes des autres utilisateurs, miroir
  des places même avec `notify_telegram = 0`, miroir du panier de l'admin seulement).
- Docs : README (section « Telegram broadcast channel (admin only) »), CHANGELOG
  `[Unreleased] / Added`, ce journal. Aucune env var, aucun changement de config.
- Verified : `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace --jobs 2` (22 suites, 451 passed / 1 ignored),
  `npm run check` (0/0), `npm run build`. Note d'environnement : le `node_modules`
  local ne portait que le binding rolldown linux sur un hôte darwin/arm64 →
  installation locale de `@rolldown/binding-darwin-arm64@1.2.13` en `--no-save
  --no-package-lock` (aucun fichier suivi modifié).
- Reste ouvert (hors périmètre) : capture auto de l'ID d'un canal via un
  `channel_post` du webhook (l'admin doit coller l'ID et ajouter le bot lui-même),
  et un canal par admin plutôt qu'un seul global.

### 2026-11-16 — Montée de `reqwest`, `jiff` et `aes-gcm`

- Constat : sur la branche `dependabot/npm_and_yarn/frontend/sveltejs/kit-3.2.0`,
  l'arbre portait trois bumps non commités (reqwest 0.12 → 0.13.5, jiff 0.2 → 1.0,
  aes-gcm 0.10 → 0.11.1). `cargo check` échouait d'abord à la résolution : reqwest
  0.13 n'a plus de feature `rustls-tls` (elle devient `rustls` = aws-lc-rs +
  `rustls-platform-verifier` ; `ca-certificates` est déjà installé dans l'image
  runtime).
- `Cargo.toml` : `reqwest = { version = "0.13.5", default-features = false,
  features = ["json", "form", "rustls"] }` — `form` est nécessaire au
  `.form(&params)` de `setWebhook` (telegram.rs). Le code d'appel reqwest n'a pas
  bougé.
- `src/main.rs` (`format_paris`) et `src/common/time.rs` (`paris_minutes_at` +
  son test d'oracle) : `Timestamp::to_zoned()` supprimé en jiff 1.0 →
  `to_zoned_datetime()` (3 sites). Les autres API utilisées (`TimeZone::get`,
  `UTC`, `fixed`, `to_offset`, `strftime`) sont inchangées.
- `src/common/crypto.rs` : `hybrid-array` (aes-gcm 0.11) n'implémente plus
  `From<&[u8]>` pour `&Key` → `Aes256Gcm::new((&key.key).into())` (depuis
  `&[u8; 32]`) aux deux sites. Le format de stockage `hex(nonce) || hex(cipher+tag)`
  et la dérivation HKDF sont inchangés : aucune rotation de `SECRET_KEY`, aucun
  mot de passe boutique à re-saisir.
- Drive-by : `src/services/rate_limit.rs` — le lien rustdoc `[`spawn_sweeper`]`
  (méthode associée, résolue nulle part) devient `[`Self::spawn_sweeper`]`. C'était
  le seul avertissement `cargo doc --no-deps`, préexistant et sans lien avec les bumps.
- Docs : CHANGELOG `[Unreleased] / Changed`, ce journal. Aucune migration, aucune
  env var, aucun changement frontend.
- Verified : `cargo check --workspace`, `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`
  (0 warning), `cargo test --workspace --jobs 2` (22 suites, 440 passed / 1 ignored).

### 2026-11-15 — Rate limiter : `CF-Connecting-IP` prioritaire (tunnel Cloudflare)

- Constat sur le commit `6e6ffed` : derrière un tunnel Cloudflare, `X-Forwarded-For` n'est **pas** fiable — l'edge CF **ajoute** la vraie IP à la fin du header sans écraser ce que le client a envoyé en tête, donc un `X-Forwarded-For: 1.2.3.4` forgé transite sous la forme `1.2.3.4, <vraie-ip>` et la 1ʳᵉ entrée (lue par `client_key`) est une valeur choisie par l'attaquant (contournement du limiter + empoisonnement du bucket d'une IP innocente). La source fiable est `CF-Connecting-IP` : écrit/écrasé par l'edge CF avec la vraie IP, inforgeable depuis l'extérieur, transmis tel quel par `cloudflared` (config réelle du site : tunnel CF déjà en place sur le VPS).
- `src/routes/auth.rs` : `client_key` réordonné sous `proxy_trusted` — 1. `CF-Connecting-IP` (trim, non-vide), 2. première entrée `X-Forwarded-For` (Nginx/Caddy classique qui écrase le header), 3. IP socket, 4. `"unknown"` (tests sans connect info). Doc du helper et doc `AppState::proxy_trusted` alignées. Le limiter lui-même (`rate_limit.rs`) n'est pas touché — seul le choix de la clé change.
- Tests : `tests/routes.rs` 58 → 59 — `forged_forwarded_for_loses_to_connecting_ip` : les deux requêtes portent le **même** `X-Forwarded-For: 9.9.9.9` forgé, mais les `CF-Connecting-IP` différents gardent des quotas séparés (3 OK sur CF-IP A, 429 sur A, 201 sur B) — preuve que le XFF est ignoré au profit du CF header. Le test XFF existant reste valide comme chemin de fallback (pas de `CF-Connecting-IP`).
- Docs : README (row `PROXY_TRUSTED` reformulée), `.env.example`, CHANGELOG `[Unreleased]` (commit dédié), ce journal.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (routes 59).

### 2026-11-15 — Pages légales : plus aucun placeholder

- Constat : le point P1 « remplir les placeholders légaux » était déjà traité en amont — `/legal-notice` (éditeur Julien Fichet, personne physique, email `julien@ficaud.xyz`, OVH SAS 2 rue Kellermann Roubaix), `/privacy` et `/terms` ne contiennent plus aucun `<mark class="placeholder">` ni note draft (l'alerte d'ouverture avait été retirée lors des commits `408885a` / `fec11ca`).
- Restait une scorie : le bloc CSS `.legal :global(mark.placeholder)` (surligneur jaune des valeurs à remplir) dans `LegalPage.svelte`, orphelin — aucun `<mark>` dans tout le frontend. Supprimé.
- Verified: `npm run check` (0/0), `npm run build` vert.
- Docs : CHANGELOG `[Unreleased]` (commit dédié), ce journal.

### 2026-11-15 — Expiration des demandes de matchs finis

- Objectif (P0) : `TicketStatus::Expired` existait dans le CHECK de `0009` mais n'était jamais posé — les demandes de matchs passés restaient `pending` à vie (modale « Pay within the 20-minute window » des mois après, pool du matcher pollué par des quotas irréalisables). Cadrage utilisateur : expiration au tick, libération des claims, purge des notifications, pas de notification utilisateur (v1). Ajustement par rapport au plan initial : les matchs finis sont identifiés par `MatchStatus::Finished` dans la snapshot calendrier (pas de parsing de date — le `kickoff` LNR n'a pas d'année), et le filet couvre aussi `accepted`/`failed` (panier jamais payé / erreur terminale : tous deux sans objet après le match).
- `src/services/tickets.rs` : nouveau `expire_stale(pool, finished_match_ids) -> usize` — transaction : `UPDATE ticket_requests SET status='expired' WHERE status IN ('pending','accepted','failed') AND match_id IN (...) RETURNING (user_id, match_id)`, libération des `ticket_offers.claimed_by` du match, purge des `match_notifications` (un match joué ne repassera plus à `Scheduled`) ; `purchased` préservé comme trace d'achat ; idempotent par construction. Liste des ids construite avec `sqlx::QueryBuilder` (binds un à un — le `format!` initial est refusé par le garde anti-injection de sqlx 0.9 ; `QueryBuilder<Sqlite>` sans paramètre de lifetime dans cette version). Retour précoce `Ok(0)` sur liste vide (pas de `IN ()` invalide).
- `src/services/bot/mod.rs` : nouveau passage `expire_finished_requests(state)` dans la boucle, entre discovery et poll — filtre `MatchStatus::Finished` sur la snapshot, no-op quand la liste est vide, `warn` sans bloquer la boucle en cas d'échec SQL.
- Tests : `tests/tickets.rs` 23 → 25 — `expire_stale_expires_and_releases_claims` (4 utilisateurs sur le match fini : pending/accepted/failed → expired, purchased préservé, demande d'un autre match intacte, claim libéré + re-claim possible, abonnement `match_notifications` purgé) et `expire_stale_is_idempotent` (2ᵉ passe 0, liste vide 0). Le wrapper de boucle (filtre trivial sur la snapshot) n'est pas testé directement.
- Docs : module header `tickets.rs` (API `expire_stale`), CHANGELOG `[Unreleased] / Added` (commit dédié), ce journal. Aucune migration (le CHECK autorise déjà `expired` avec colonnes payload), aucune env var, aucun changement frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (toutes suites vertes, tickets 25).

### 2026-11-15 — Rate-limiting sur `/api/register` et `/api/login`

- Objectif (cadrage utilisateur) : garde anti-force-brute / anti-abus de création de comptes avant la mise en ligne. Choix validés : **login = 5 échecs / 15 min** (échecs seulement, un succès remet le compteur), **register = 3 requêtes / h** (toutes les tentatives), IP = socket peer par défaut, `X-Forwarded-For` uniquement si `PROXY_TRUSTED=true` (proxy de confiance), réponse `429` + `Retry-After`.
- `src/services/rate_limit.rs` (nouveau) : `RateLimiter` in-memory à fenêtre glissante — slots par policy **et** par clé client (`Kind { Login, Register }`, pas de discrimination par valeur de `limit`, piège du premier jet corrigé), horloge injectable (`with_now`) pour des tests sans sleep ; API `check` (lecture seule, retourne le `retry_after` en s), `record`, `admit` (check+record), `clear` (succès du login), `sweep` + `spawn_sweeper` (tokio, toutes les 10 min, purge des clés abandonnées — le sweep ne retire une clé que si **les deux** slots sont vides). Les requêtes refusées ne sont pas enregistrées : le martelage ne prolonge pas le blocage.
- `src/common/error.rs` : `AppError::TooManyAttempts(u64)` → `429 too_many_attempts` avec en-tête `Retry-After`.
- `src/routes/auth.rs` : extracteurs `HeaderMap` + `Option<Extension<ConnectInfo<SocketAddr>>>` (present en prod via `into_make_service_with_connect_info`, `None` dans les tests → clé `"unknown"`) + helper `client_key` ; `register` fait `admit` avant tout (tentative invalide comptée), `login` fait `check` puis `record` sur les échecs de credentials (email invalide → 400 non compté) et `clear` au succès. La recherche + le `verify_password` sont fusionnés en un `filter` : une seule branche d'échec enregistre.
- `src/services/state.rs` : `rate_limiter: Arc<RateLimiter>` + `proxy_trusted: bool` ; `main.rs` les construit (`env_flag("PROXY_TRUSTED", false)`) et lance le sweeper ; `axum::serve` passe à `into_make_service_with_connect_info::<SocketAddr>` (sinon pas de connect info → tous les clients partagés).
- Tests : `rate_limit.rs` unit 6 (admit/limite/re-lecture, fenêtre glissante, `check` sans enregistrement, `clear`, isolation clés+policy, sweep avec un cas register-only) ; `tests/routes.rs` 54 → 58 (429 register après 3, 429 login après 5 refus, succès qui remet le compteur, keying XFF avec proxy de confiance — 3 sur l'IP A puis 429, IP B toujours libre). Gotchas : `HeaderMap` vient de `axum::http::header`, pas de `axum::extract` ; `Extension<T>` implémente `OptionalFromRequestParts` (pas `ConnectInfo` lui-même) ; clippy exige un `Default` sur `RateLimiter`.
- Docs : README (row `PROXY_TRUSTED`), `docker-compose.yml`, `.env.example`, CHANGELOG `[Unreleased] / Added` (commit dédié), ce journal. Aucune migration, aucun changement de frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (lib 136, routes 58, toutes suites vertes).

### 2026-11-15 — Rafraîchissement des stats revente à l'ouverture de la modale

- Objectif (journal 2026-11-14 « Reste ouvert ») : éviter des nombres périmés dans la modale de demande si le bot réclame des places pendant que la page est ouverte. Ajustement par rapport au plan initial : les matches sont dans un état **local** de `+page.svelte` (chargés par `getTeamMatches`, pas dans le `load` du `+page.ts`), donc `invalidateAll()` n'aurait rien rechargé — le re-fetch passe par l'API déjà en place.
- `frontend/src/routes/+page.svelte` : nouveau `openRequest(match)` câblé sur le bouton robot — ouvre la modale immédiatement avec les données en main, puis re-fetch silencieux de `getTeamMatches(selected)` (sans passer par `loading`, pas de flash « Loading… ») et remplacement du `matches` ; le `MatchView` rafraîchi est poussé dans la modale via `updateMatch`. Échec réseau ignoré (les valeurs déjà affichées restent).
- `frontend/src/lib/components/TicketRequestModal.svelte` : nouveau `export function updateMatch(next)` — garde sur `match?.id === next.id` pour qu'une réponse tardive ne puisse pas écraser un autre match ouvert entre-temps. `seatsSeen`/`seatsClaimed` sont des `$derived` de `match`, la mise à jour est réactive sans autre changement.
- Tests : aucun framework de test frontend en place — `npm run check` (0/0) et `npm run build` verts.
- Docs : CHANGELOG `[Unreleased]` (commit dédié, hors commit code), ce journal. Aucun changement backend.

### 2026-11-14 — Mode Duo : détection des paires adjacentes fraîches

- Objectif : rendre le mode Duo sélectionnable dans la modale de demande et servi par le matcher d'achat. Cadrage utilisateur : une seule paire maximum, budget **par place**, détection sur des tickets **frais** du même pack, validée par la **parité** des numéros de siège (voisins = `1 & 3` ou `2 & 4`, rang et bloc identiques), tri frais d'abord puis prix par place. Aucune migration (les CHECK de `0012` autorisent déjà `kind = 'duo'`, `max_price_cents` seul).
- `src/services/bot/purchases.rs` :
  - `candidate_requests` → `kind IN ('single', 'duo', 'group')` ; docs du module et du `PurchaseCandidate.max_price_cents` alignées (Duo = budget par place).
  - `plan_duo(match_id, candidate, available, fresh)` : pack atomique de **exactement 2 billets**, les deux présents dans `fresh` (fraîcheur = critère dur, pas seulement un tri), `is_duo_pair` (même bloc, même rang, `seat_number > 0`, même parité), prix unitaire ≤ `max_price_cents` ; retient la première paire éligible (ordre partagé : frais puis prix), l'évince du pool, quota `DUO_SEATS = 2`.
  - Motif de skip compté : `no valid fresh duo pack (N pack(s) not a pair, M pair(s) not fresh, P pair(s) with non-adjacent seats, K pair(s) above budget 49.00 €, cheapest seat on resale …)`. Cas `claimed == 1` → « a duo pack cannot be split » ; `>= 2` → « order already complete ».
  - Bug corrigé au passage : le `total` du `PlanCheckout` était calculé par `_ => places` et aurait donné `0` pour un Duo → match explicite `Single | Duo | Group` (`Notify` inatteignable). `progress_suffix` gagne la branche Duo (`x/2 filled`).
- Frontend : `TicketRequestModal.svelte` n'enveloppe plus l'option Duo dans `{#if kind === 'duo'}` (elle est toujours visible), libellé « Duo (2 adjacent seats) », champ « Max price per seat », erreur `per seat`, hint « pair bought as a single resale listing / same row, same side of the aisle ». `types.ts` documente le budget par place. `api.ts` inchangé (le wire `{kind:'duo', max_price_cents}` existait déjà).
- Checkout : aucun changement (un plan duo = un pack = un POST ; `total = 2` alimente la progression et la clôture `accepted`), verrouillé par un test d'intégration.
- Tests : `purchases.rs` unitaires 22 → 33 (11 Duo : pair 19/21, pair pair 2/4, parité mixte, rang/bloc différents, pack de 1 ou 3, non frais / un seul frais, budget par place, paire la moins chère, un seul duo max + complétion, numéros non parsés, claim partiel, liste vide, credentials) ; `tests/purchases.rs` 20 → 26 (`notify_and_duo_are_never_planned` → `notify_is_never_planned`, + 6 tests Duo : plan nominal, fraîcheur des deux billets, parité/rang, trio, budget par place, paire la moins chère) ; `tests/checkout.rs` 19 → 20 (`a_duo_plan_adds_the_whole_pack` : 1 POST, 2 claims, `accepted`, alerte `2/2`).
- Conséquence assumée de la fraîcheur stricte (choix utilisateur) : un pack duo enregistré par un scan **antérieur** à la création de la demande, ou dont le checkout a été sauté faute de credentials, n'est **jamais** replanifié — `record_offers` n'insère une offre qu'une fois et rien ne la réinsère. Documenté dans l'en-tête du module. Le flux nominal (demande créée avant l'apparition des places) est servi dès la vague qui les insère.
- Docs : CHANGELOG `[Unreleased] / Added`, ce journal. Aucune variable d'environnement, aucun changement de schéma.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --jobs 2` (lib 129, purchases 26, checkout 20, routes 54, tickets 23), `npm run check` (0/0), `npm run build`.
- Reste ouvert (hors périmètre) : le matcher n'est déclenché que sur une vague de sièges **frais** (`plan_checkouts_with_fresh` n'est appelé que si `fresh_seats` est non vide) ; une demande créée alors qu'un duo est déjà en vente attend donc un nouvel arrivage, comme les autres kinds.

### 2026-11-14 — Statistique `seats_claimed` dans la modale de demande

- Objectif : compléter la stat `seats_seen` (2026-11-14) par le nombre de places déjà réclamées par le bot (`ticket_offers.claimed_by IS NOT NULL`), affiché dans la modale de demande de billets. Choix utilisateur : un seul bloc statistique en bas de la modale, et la ligne « claimed » masquée tant que le total est 0.
- `src/services/tickets.rs` : `seats_seen_counts` → `seats_stats_counts(pool) -> HashMap<i64, SeatCounts>` ; nouveau `SeatCounts { seen, claimed }` (Debug/Clone/Copy/PartialEq/Eq) rempli par une seule requête `SELECT match_id, COUNT(*), COUNT(claimed_by) … GROUP BY match_id`. `claimed` retombe à zéro quand un `reset` libère les claims (même `claimed_by = NULL`). Doc mise à jour.
- `src/routes/calendar.rs::team_matches` : zip de la map unique, remplit `seats_seen` **et** `seats_claimed` (le stub `// let claimed =` et le champ non rempli qui cassaient la compilation sont réglés).
- `src/services/calendar.rs` : doc de `seats_claimed` reformulée (l'ancienne disait « sent to the user », ce n'est pas ce que compte la requête).
- Frontend : `types.ts` → `MatchStats.seats_claimed: number` ; `TicketRequestModal.svelte` — les hints dupliqués dans les options Single et Group sont retirés (celui de Group était un `<p>` dans un `<label>`, HTML invalide + clic qui basculait le radio) au profit d'une ligne dans le bloc `.statistic` du bas (« The bot has claimed **N seats** for you so far »), affichée seulement si `seats_claimed > 0`.
- Fix de compilation pré-existant : le WIP quiet-hours (journal 2026-11-14) laissait un test `checkout_should_run_gates_on_both_conditions` sans la fonction → ajout de `checkout_should_run(cart_enabled, is_quiet_hours)` dans `bot/mod.rs` et usage au site d'appel (condition déjà inline `cart_enabled && !is_quiet_hours`).
- Tests : `tests/tickets.rs` 23 (`seats_stats_counts_group_and_count_claims` : map vide, `{seen: 2, claimed: 1}` après `claim_seat`, `{seen: 1, claimed: 0}` sans claim) ; `tests/routes.rs` 54 (`team_matches_reports_the_bot_seats_seen` : 1 des 2 seats UBB réclamé → `seats_claimed = 1`, Bayonne toujours `stats: null`).
- Docs : CHANGELOG `[Unreleased] / Added`, ce journal. Aucune migration, aucune env var nouvelle.
- Reste ouvert : rafraîchir les stats à l'ouverture de la modale (`invalidateAll`) pour éviter des nombres périmés si le bot réclame des places pendant que la page est ouverte.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --jobs 2` (23 suites vertes, lib 118, tickets 23, routes 54), `npm run check` (0/0), `npm run build`.

### 2026-11-14 — Mentions légales : hébergeur OVH

- La page `/legal-notice` (`frontend/src/routes/legal-notice/+page.svelte`) portait un bloc « Hosting provider » Orange SA (placeholder hérité du premier jet). Remplacé par les mentions officielles d'OVH SAS : 2 rue Kellermann, 59100 Roubaix, France, +33 9 72 10 10 07, www.ovhcloud.com. Aucun autre fichier touché (la privacy policy ne nomme pas d'hébergeur).
- Verified: `npm run check` (0 erreur/0 warning), `npm run build` (page présente dans le bundle client).

### 2026-11-14 — Page « Report a bug » (`/feedback`) + carte admin

- Objectif : donner aux utilisateurs un canal de retour (bug report ou suggestion) sans passer par un canal externe. Cadrage validé : comptes **actifs** seulement (extracteur `ActiveUser`), contenu = radio `bug`/`suggestion` + message borné, stockage SQLite + **email best-effort à l'admin**, aucun statut de suivi, pas de pièce jointe, pas de réponse admin (v1).
- Migration `0015_create_feedback_reports.sql` : `feedback_reports (id PK AUTOINCREMENT, user_id FK users ON DELETE CASCADE, kind CHECK IN ('bug','suggestion'), message, created_at)` + index `created_at`. Volontairement minimal (pas de colonne statut).
- `src/services/feedback.rs` (nouveau, racine de `services/` comme `tickets.rs`) : `FeedbackInput` (enum taggé `{"kind": ...}`, `is_valid()` = message trim-non-vide ≤ 4000 chars — même borne front), `FeedbackKind` (`sqlx::Type` + serde lowercase, `as_str()`), `FeedbackReportView` (inclut `reporter_email` via sous-requête `(SELECT email FROM users …)` — l'email de l'auteur n'est lu que côté admin/retour de création), `submit` (`INSERT … RETURNING`, log info `feedback report submitted`), `list_all` (newest first, `ORDER BY created_at DESC, id DESC`), `admin_emails` (`role = 'admin'`).
- Email admin : payload `ReportAlert {reporter_email, kind, message}` dans `channels/alerts.rs` (`subject()` = « New bug report from {email} » / « New suggestion from … », `plain_text()`, `message_html()` = `escape_html` + `\n` → `<br>` — le texte utilisateur est libre, le template HTML n'échappe pas) ; `Mailer::send_report_alert` (+ Resend/Noop), template `templates/report_alert.html` (design « Match Day ») + `DEFAULT_REPORT_ALERT_HTML` intégré, `load_templates` lit `report_alert.html`. `RecordingMailer` (tests/common) gagne `report_alerts` — gotcha déjà connu : toute nouvelle méthode du trait casse la compilation des tests si elle n'est pas implémentée.
- `src/routes/feedback.rs` : `POST /api/feedback` (`ActiveUser`, `201` + vue créée ; `400 invalid_feedback` via nouvelle `AppError::InvalidFeedback`) puis `notify_admins` best-effort (échec d'envoi ou de lecture des admins → `warn`, le report reste stocké) ; `GET /api/admin/feedback` (`AdminUser`). Câblé dans `lib.rs` (`/api/feedback`, `/api/admin/feedback`).
- Frontend : `types.ts` (`FeedbackKind`, `FeedbackInput`, `FeedbackReportView`), `api.ts` (`submitFeedback` avec `apiError`, `listFeedback`), page `routes/feedback/+page.ts` (garde : pas de session → `/login`, statut ≠ `active` → `/`) + `+page.svelte` (radio bug/suggestion, textarea avec compteur 4000, validation inline désactivant Save, alerte succès avec l'id retourné), lien « Report a bug » dans le **footer** (choix utilisateur ; `aria-label` du nav footer élargi à « Site pages »), carte « Feedback » sur `/admin` (tableau kind/from/message/date, newest first, chargée côté client via `listFeedback()`), badges `.badge-bug` / `.badge-suggestion` dans `app.css`.
- Tests : service `tests/feedback.rs` → 6 (stockage + vue avec email, suggestion, rejet blank/oversize, ordre newest-first + emails distincts, cascade sur suppression du user, `admin_emails` admins only) ; `tests/routes.rs` 49 → 54 (201 + notification à l'admin uniquement via `RecordingMailer`, 401/403 sur la soumission, 400 `invalid_feedback`, GET admin-only 401/403, liste admin newest-first) ; `tests/mailer.rs` 9 → 12 (transport : sujet/texte/HTML avec message échappé + `<br>`, label « suggestion »).
- Docs : README (phrase d'intro), CHANGELOG `[Unreleased] / Added`, ce journal. Aucune env var nouvelle, aucun changement de schéma existant.
- Reste ouvert (hors périmètre v1) : pièces jointes/screenshots, statut de suivi (open/resolved), réponse de l'admin à l'auteur, rate-limiting (le site est login-gated ; la borne de longueur suffit).
- Verified: `cargo fmt --check` implicite (cargo fmt passé), `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (403 tests, 21+ suites vertes), `npm run check` (0 erreur/0 warning), `npm run build`.

### 2026-11-14 — Statistique `seats_seen` sur `MatchView`

- Objectif : donner à l'utilisateur un contexte de revente dans la modale de demande de billets (« N tickets have been detected ») — décision plan : stats de base sans migration (`seats_seen` seulement), affichées dans la modale uniquement ; le service calendar reste DB-free, l'assemblage se fait au niveau route.
- `src/services/calendar.rs` : nouveau `MatchViewStats { seats_seen: u32 }` ; `MatchView` gagne `stats: Option<MatchViewStats>` (toujours `None` dans `home_matches`, qui reste sync sans accès DB — le champ est rempli ailleurs).
- `src/services/tickets.rs` : nouveau `seats_seen_counts(pool) -> HashMap<i64, u32>` — `SELECT match_id, COUNT(*) FROM ticket_offers GROUP BY match_id` ; chaque ligne compte une fois (PK `(match_id, pack_id, ticket_id)`), les matches jamais vus sont absents de la map. Placé à côté de `record_offers` (même table).
- `src/routes/calendar.rs::team_matches` : zippe la liste du calendrier avec la map des counts par `id` LNR (les offers ne sont enregistrées que pour les encounters résolus, donc les clés s'alignent) ; match sans offre → `stats: null`.
- Frontend : `types.ts` (`MatchStats`, `MatchView.stats: MatchStats | null`) ; `TicketRequestModal.svelte` — le stub `ticketStats = 4` est remplacé par `seatsSeen` dérivé de `match?.stats?.seats_seen ?? null`, le bloc `.statistic` est masqué quand `null` (sinon l'utilisateur croirait que le bot a tourné et n'a rien vu).
- Tests : `tests/tickets.rs` → 23 (`seats_seen_counts_group_by_match` : map vide, groupement par match, re-scan non compté deux fois via `record_offers`) ; `tests/routes.rs` → 49 (`team_matches_reports_the_bot_seats_seen` : 2 offres sur l'UBB → `seats_seen=2`, Bayonne sans offre → `stats: null`).
- Docs : CHANGELOG `[Unreleased] / Added`, ce journal. Aucune migration, aucun changement de schéma.
- Reste ouvert (périmètre plan : étape suivante possible) : `seats_claimed` (`claimed_by IS NOT NULL`), statut « revente ouverte » (`resale_links.last_scan_status`), migration prix (`price_cents` sur `ticket_offers`), badge sur les cartes de match.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (21 suites vertes), `npm run check` (0 erreur/0 warning), `npm run build`.

### 2026-11-13 — Toolchain Rust épinglé à 1.100.0

- Constat : aucune version de Rust n'était épinglée — `.devcontainer/Dockerfile` installait `stable` via rustup, le `Dockerfile` de prod tirait `rust:1-slim`, pas de `rust-toolchain.toml`. Résultat : la CI (dans le devcontainer) suivait `stable` — déjà 1.100.0 depuis le 2026-11-09 — pendant que le poste de dev était resté en 1.94.1 (2026-03-25), soit 6 releases d'écart. Choix utilisateur : épingler la version dans le repo **et** mettre à jour le poste (l'alternative « `stable` partout » est écartée : c'est elle qui a produit la dérive).
- `rust-toolchain.toml` (nouveau, racine) : `channel = "1.100.0"`, `components = [rustfmt, clippy, rust-src, rust-analyzer, llvm-tools-preview]`, `profile = "minimal"`. Le pin s'applique à tout `cargo` lancé dans le workspace (poste, conteneur, CI).
- `.devcontainer/Dockerfile` : `--default-toolchain stable` → `1.100.0` + commentaire de synchro. Indispensable : sans le toolchain pré-installé, rustup téléchargerait ~200 Mo **à chaque run CI** (conteneur éphémère) malgré le pin.
- `Dockerfile` : `FROM rust:1-slim` → `FROM rust:1.100-slim`. `rust-toolchain.toml` n'est volontairement **pas** copié dans le stage builder : le toolchain vient de l'image, aucun `rustup download` au build.
- Cargo 1.100 introduit le lint `unused_dependencies` (warn par défaut) qui a révélé deux dettes dans `bot/parser/Cargo.toml` : `openssl` 0.10 était déclaré sans aucun usage (le lien OpenSSL vient de `curl-sys` via `openssl-sys`, qui reste dans `Cargo.lock`) → supprimé ; `flate2` n'est utilisé que par le helper `#[cfg(test)]` de `bot/parser/src/fixture.rs` → déplacé en `[dev-dependencies]`.
- Poste local : `rustup self update` (1.29.0 → 1.29.3) puis `rustup toolchain install 1.100.0 --profile minimal -c rustfmt -c clippy -c rust-src -c rust-analyzer -c llvm-tools-preview` et `rustup default 1.100.0` (l'ancien `stable` 1.94.1 reste installé, inutilisé dans ce repo).
- Docs : README (prérequis « Rust 1.100.0 » + phrase sur le pin et l'installation automatique), CHANGELOG `[Unreleased] / Changed`. Aucune migration, aucun changement de code métier, de frontend ni d'édition (2021 pour `ovalbot`/`calendar`, 2024 pour `parser`/`scanner`).
- Verified (host, `rustc 1.100.0`, 21 suites) : `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` (0 warning, sortie propre), `cargo test --workspace --jobs 2` (21 suites vertes, 387 tests, 0 échec), `cargo build --release`, `cargo doc --no-deps`. Aucun lint clippy ni retouche rustfmt nécessaire sur les 6 releases d'écart.
- Verified (conteneurs) : `docker build -f .devcontainer/Dockerfile` vert — `rustc 1.100.0` + les 5 composants présents, et `rustup show active-toolchain` dans le workspace monte sur `1.100.0-aarch64-unknown-linux-gnu (overridden by /workspace/rust-toolchain.toml)` **sans aucun téléchargement** (le pin retombe sur le toolchain de l'image). `rust:1.100-slim` sert bien `rustc 1.100.0` et le tag est multi-arch (amd64 + arm64/v8). Note : le premier build a échoué sur un timeout réseau vers `sh.rustup.rs` (builder), sans lien avec le changement — relance immédiate verte.
- Bump suivant : `rust-toolchain.toml` + `.devcontainer/Dockerfile` + `Dockerfile` (3 endroits à garder synchro), puis `rustup toolchain install <version>` et les gates ci-dessus.

### 2026-11-14 — Détection du passage en quiet hours + condition checkout corrigée

- Objectif : le loop de scan calculait `quiet.is_quiet_hours()` à chaque tick (`bot/mod.rs`) sans rien détecter du **changement d'état**. Choix utilisateur validé en amont : log seulement à la transition (pas d'action), et correction dans le même passage d'une condition checkout inversée. Une variable globale (`static`/`AtomicBool`) a été écartée : la tâche `tokio::spawn` de `spawn()` est le seul consommateur, et l'état local de boucle est le pattern existant (`last_refresh: Option<Instant>`).
- **Worktree trouvé en cours** : `quiet_hours.rs` portait un `previous_sate: bool` ajouté dans le struct `QuietHours` (avec `Ok(QuietHours { start, end, 0 })` — ne compilait pas, `DEFAULT` et tous les tests constructeurs orphelins). Écarté : le struct est `Copy`, sert de const `DEFAULT`, et l'état de transition n'est pas une propriété de la fenêtre mais du loop → `git restore` puis implémentation du plan validé.
- `src/services/bot/quiet_hours.rs` :
  - `QuietChange { Started, Ended }` + `phase_change(previous: Option<bool>, current: bool) -> Option<QuietChange>` — décision pure, `None` au tick de démarrage (jamais de fausse transition au cold start). Le DST est géré gratuitement (comparaison de deux ticks consécutifs, le gap/overlap étant dans la même phase).
  - `impl Display for QuietHours` → `HH:MM–HH:MM` (en dash, zéro-paddé), pour les lignes de log.
  - 6 tests : `phase_change` (startup silencieux, Started/Ended, pas de switch), Display (night, custom, day-window construite en littéral — `new` refuse une fenêtre 0..59 non-wrapping, première version du fixture a crahé sur `StartInferiorToEnd`).
- `src/services/bot/mod.rs` : la boucle gagne `let mut in_quiet: Option<bool> = None;` — chaque tick calcule `quiet_now`, logge `quiet hours started (23:00–08:00): checkout suspended` / `quiet hours ended (…): checkout resumed` via `phase_change`, puis passe `quiet_now` à `poll_links` (signature inchangée).
- Fix `bot/mod.rs:347` : `if state.cart_enabled || is_quiet_hours` lançait le checkout **pendant** la nuit même sans `CART_ENABLED` (contraire au README). Nouveau `checkout_should_run(cart_enabled, is_quiet_hours) -> bool` (`&&`), plus deux branches de log distinctes : `checkout paused (quiet hours), purchase plans logged only` (nuit) vs `checkout disabled (CART_ENABLED), purchase plans logged only` (jour, flag off). Le matching tourne toujours : plans décisions seulement, rien d'exécuté.
- Tests : `checkout_should_run_gates_on_both_conditions` (4 cas) dans le module de tests de `bot/mod.rs`.
- Docs : CHANGELOG `[Unreleased]` (`Added` transition + `Fixed` condition), ce journal. Aucune migration, aucune env var nouvelle, aucun changement frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (toutes suites vertes, lib 118), smoke live : fenêtre 18:41–18:40 (start=1121, end=1120) + `BOT_SCAN_INTERVAL_SECS=5` → `quiet hours started (18:41–18:40): checkout suspended` au passage de la minute, aucun faux log au démarrage.
- Reste ouvert : rien (transition log-only validée). Si un jour on veut du rattrapage au réveil (poll immédiat à la sortie), `phase_change` donne déjà le bon signal.

### 2026-11-11 — CI : DNS des conteneurs de build (systemd-resolved + `docker` driver)

- Problème (CI rouge depuis le 2026-11-09) : les 5 jobs `devcontainers/ci` échouent à l'étape `apt-get` de `.devcontainer/Dockerfile` avec `Could not resolve 'archive.ubuntu.com'` / `'security.ubuntu.com'`, après ~40-80 s de timeout par hôte. Le pull de `ghcr.io/busymoood/dotfiles-docker:v0.6.0` réussit pourtant dans le même build.
- Diagnostic : l'historique des runs GitHub exonerait le commit suspect (`a59ca0ab`, réécriture du Dockerfile) — **ce commit était vert le 2026-11-08 17:50, 5/5 jobs**. La casse apparaît le 9 sans changement de Dockerfile. Les logs montrent `Runner Image 20261101.360.1` (Ubuntu 24.04.5), `#0 building with "default" instance using docker driver`, et un échec limité aux `RUN` : buildkitd (namespace de l'hôte) résout, les conteneurs de build non. Cause : l'hôte résout via systemd-resolved (`127.0.0.53`, loopback injoignable depuis le netns du build) ; avec le driver `docker`, BuildKit retombe alors sur `8.8.8.8`/`8.8.4.4`, bloqués sur le réseau Azure/GitHub. Le DNS Canonical et les miroirs étaient sains (vérifiés en HTTP 200 depuis un autre réseau) et aucun incident GitHub n'était déclaré.
- Correctif (`.github/workflows/ci.yml`, les 5 jobs) : `docker/setup-buildx-action@v4` avant chaque `devcontainers/ci`, avec `buildkitd-config-inline` → `[dns] nameservers=["168.63.129.16", "1.1.1.1"]` (le résolveur plateforme Azure est toujours joignable ; `[dns] nameservers` n'accepte que des IP). Le builder `docker-container` devient celui par défaut, donc le CLI devcontainer (`docker buildx build` sans `--builder`) l'utilise. `push: never` inchangé → pas de `packages: write`.
- Retiré dans le même passage : les boucles de retry `apt` ajoutées la veille dans `.devcontainer/Dockerfile` et dans `Dockerfile` (stages builder et runtime). Elles ne pouvaient rien contre un résolveur faux (5 × ~100 s puis échec, constaté sur les runs de 15:22 et 15:42) ; la cause étant fixée au niveau du builder, l'`apt-get` simple est restauré. `deploy.yml` n'a pas bougé : il utilise déjà `setup-buildx-action@v4` (son build du 11/11 à 15:23 était vert sur les mêmes runners).
- Vérification : `ci.yml` parsé (`npx js-yaml`) + assertions structurelles (1 step buildx et 1 step devcontainers par job, config `[dns]` avec 168.63.129.16) ; aucun `ok=0`/`for attempt`/`Acquire::Retries` résiduel dans les Dockerfiles ; `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace` inchangés (aucun code Rust touché).
- À confirmer : le prochain run CI. Si `apt` échoue encore, c'est que 168.63.129.16 n'est pas joignable depuis le netns du build → repli sur l'option image devcontainer préconstruite sur GHCR.

### 2026-11-07 — Pelouse détectée par le prix (`15.00 €`), plus par la catégorie

- Problème (signalé par l'utilisateur) : le poll de 18:57 a bien loggé la place pelouse `pack_id=35596 ticket_id=51955` (Bayonne 8/11, `price=15.00`, `full_name=Tribune PELOUSE • …`), mais le matcher Group ne l'a pas prise. Diagnostic : `is_pelouse` ne regardait que `composition.category` ; la page live nomme la catégorie `CATÉGORIE 8` (catégorie tarifaire Drupal, id `8008`), pas `PELOUSE`. Le test `takes_the_live_pelouse_seat_as_a_candidate` était figé sur `category="PELOUSE"` (libellé du 29/10) → régression silencieuse. Vérifié sur la page live du 07/11 : un seul pack à `15.00` (le pelouse), tous les autres à `33.00`–`59.00`.
- `src/services/bot/purchases.rs`: nouvelle constante `PELOUSE_PRICE_CENTS = 1_500` ; `is_pelouse` = `parse_price_cents(&seat.price) == Some(PELOUSE_PRICE_CENTS)` — le prix unitaire `15.00 €` est le seul critère, plus aucune dépendance à `category`, `bloc` ou `full_name`. Doc du module et de `plan_group` alignées. Motif de skip : `no unclaimed pack at the Pelouse rate (15.00 €; need N more)` + compteur `N pack(s) at another price`.
- Tests : `pelouse_detection_is_case_insensitive` → `pelouse_detection_is_price_based` (`15.00`/`15`/`15,00` → true même avec `CATÉGORIE 8` ; `14.99`/`16.00`/`33.00` → false même avec `"PELOUSE"`) ; test live mis à jour sur la forme exacte du 07/11 (`pack 35596`, `CATÉGORIE 8`, `Siège 230`, `15.00`) ; nouveau `plan_group_ignores_a_pelouse_labelled_pack_at_another_price` (49,00 étiqueté PELOUSE refusé) ; fixtures `49.00/Pelouse` corrigées ; assertions de motif de skip mises à jour.
- Choix utilisateur : **pas de refresh** et pas de changement du déclenchement — le matcher reste sur les offres fraîches ; la place `51955` déjà en base ne sera pas reprise, on attend la prochaine offre pelouse (un nouveau couple `(pack_id, ticket_id)`).
- Docs : CHANGELOG `[Unreleased]` (`Fixed`), ce journal. Aucune migration, aucun changement de schéma ni de frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (lib 79, checkout 19, purchases 20, routes 48, parser 79, calendar 34).

### 2026-11-04 — `SECRET_KEY` : dérivation HKDF-SHA256 (au lieu d'un SHA-256 nu)

- Signalement (scanner de sécurité) : `src/common/crypto.rs:45` passait le `SECRET_KEY` dans `Sha256::digest` pour fabriquer la clé AES-256 du coffre d'identifiants boutique — motif « secret/password haché avec une fonction non coûteuse » (CWE-916 malgré la nature du secret). Diagnostic : `SECRET_KEY` est du matériel de clé (`openssl rand -base64 48`), donc l'attaque par force brute n'est pas le risque ; mais rien n'impose cette entropie (un opérateur peut mettre un mot de passe) et un hash nu n'est pas une fonction de dérivation de clé. Choix utilisateur : corriger (pas de suppression de règle), et **rupture nette** (pas de double clé de lecture).
- `Cargo.toml` : `hkdf = "0.13"` ajouté, `sha2` 0.10 → 0.11 (hkdf 0.13 est en digest 0.11 ; `sha2` n'était utilisé que par `crypto.rs`). Les deux versions étaient déjà résolues dans `Cargo.lock`/cache via `sqlx-postgres` → build hors ligne.
- `src/common/crypto.rs` : `SecretKey::from_passphrase` dérive via `Hkdf::<Sha256>::new(Some(KDF_SALT), secret).expand(KDF_INFO, &mut key)` avec deux constantes de séparation de domaine (`…shop-credentials.salt.v1` / `…shop-credentials.aes-256-gcm.v1`) — la clé d'un futur usage du même `SECRET_KEY` ne peut pas entrer en collision. `from_env` inchangé (vide/absent → `None`, fail-closed). En-tête de module et docs de `SecretKey` réécrits (« secret de serveur », pas « passphrase »), avec la conséquence de rotation.
- Rupture assumée : les ciphers stockés avec l'ancienne clé ne se déchiffrent plus. Chemin déjà en place et vérifié : `load_credentials` → `AppError::Crypto` (500), le dry-run logge `credentials=unreadable` et saute le plan, l'utilisateur re-saisit son mot de passe dans la modale. La base de dev locale avait 0 cipher stocké (6 utilisateurs).
- Tests `crypto.rs` 7 → 9 : `derivation_is_not_a_bare_sha256_of_the_secret` (garde-fou de régression : la clé ≠ `Sha256::digest(secret)`) et `derivation_is_deterministic` (même secret → même clé, sinon plus aucun cipher ne se déchiffre). Les 7 existants (roundtrip, nonce frais, format hex, mauvaise clé, tag altéré, stockage malformé, secrets distincts) inchangés ; `tests/shop.rs` et `tests/checkout.rs` n'ont pas bougé (même `from_passphrase`, chiffrement/déchiffrement symétriques).
- Docs : README (row `SECRET_KEY` → HKDF-SHA256 + « changer la clé rend les mots de passe stockés illisibles, l'utilisateur les re-saisit »), CHANGELOG 1.0.0 (`Changed`), ce journal.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2`.

### 2026-11-04 — Alertes panier : progression cumulée (`claimed`) au lieu du delta de vague

- Problème (signalé par l'utilisateur) : `CartAlert.added` était le **delta d'une vague** (`0` en début d'`execute_plan`, `+= tickets.len()` par pack ajouté). Une commande de 4 places servie en plusieurs vagues affichait donc `1/4` puis `1/4`/`2/4`… au lieu du contenu réel du panier, et un login refusé annonçait « interrompu après 0 place(s) » même avec 3 places déjà au panier.
- `src/services/channels/alerts.rs`: `CartAlert` gagne `claimed: usize` (« places détenues dans le panier après la vague », même source que la clôture) ; `added` reste le delta de la vague (doc corrigée) ; `progress()` = `claimed/total` ; `plain_text` et `telegram_text` (branche échec) rapportent `claimed`, la phrase « N place(s) ajoutée(s) » conserve le delta. Doc du champ `total` inchangée.
- `src/services/bot/checkout.rs`: nouveau `claimed_total(state, match_id, user_id) -> Option<usize>` → `purchases::claimed_count` (`warn` + `None` si la requête échoue) ; `wave_alert(target, added, claimed, total, failed)` ; les deux sites (login refusé → `(0, claimed|0, total, true)` ; fin de vague → `(added, claimed|added, total, hard_failure)`) et la **clôture `accepted` réutilisent le même `claimed`** (une seule requête, plus de double lecture) — mais seul un compte réellement lu peut clore la demande (`None` = clôture reportée, journalisée), l'alerte retombant alors sur le delta de la vague. Le garde-fou `added == 0 && !hard_failure` reste sur le delta : une vague qui n'ajoute rien n'envoie toujours rien.
- `src/services/channels/mailer.rs`: sujets basés sur le cumul — échec `"{progress} places"` (« 2/4 places »), succès `"{claimed} place(s) au panier"` ; documente `{{added}}` (delta) vs `{{progress}}` (cumul) dans `send_cart_alert` et `EmailTemplates`.
- `templates/cart_ready.html` / `DEFAULT_CART_ALERT_HTML`: aucun changement de placeholder — la ligne « {{added}} place(s) ajoutée(s) au panier — {{progress}} au total » devient juste (delta + cumul).
- `src/services/notifications.rs`: le log `cart alert processed` porte `added` et `claimed`.
- Tests: `tests/checkout.rs` 17 → 19 — `second_wave_reports_the_cart_content` (vague 1 : 1 place → `(1,1,4)` ; vague 2 : 2 places → `(2,3,4)`, `progress() == "3/4"`) et `refused_login_reports_the_cart_content` (2 places d'une vague précédente puis login refusé → `(0,2,4)`, `2/4`) ; assertions des 7 autres tests complétées avec `claimed` (`progressive_waves_complete_the_order` : 2ᵉ mail `(2,4,4)`). `tests/mailer.rs`: `added 1 / claimed 2 / total 4` → sujet « 2 place(s) », texte « 1 place(s) ajoutée(s) » + « 2/4 », échec « 2/4 places ». Unit `alerts` : télégramme `added 2 / claimed 3` → « 3/4 » et « 3 place(s) dedans », `plain_text` échec « après 2 place(s) ».
- Docs: CHANGELOG 1.0.0, ce journal. Aucune migration, aucun changement de schéma ni de frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites ; lib 76, checkout 19, mailer 9, routes 48, tickets 22, parser 79).

### 2026-11-03 — Valider / relancer une demande close (accepted/failed)

- Objectif: une demande `accepted` (places au panier, en attente de paiement) ou `failed` (erreur terminale) était définitivement verrouillée — impossible de confirmer l'achat, de libérer les places ou de relancer le bot sans passer par SQL. Choix utilisateur : boutons dans la **modale existante**, reset = retour à `pending`, autorisé uniquement sur `accepted`/`failed`.
- `src/services/tickets.rs`: nouveau `StatusOutcome {Moved, Already, Refused, NotFound}` + `mark_purchased` (`accepted → purchased`, idempotent si déjà `purchased`, refusé depuis pending/failed) + `reset` (transaction : `accepted|failed → pending` **puis** libération des `ticket_offers.claimed_by` du couple `(match_id, user_id)`, sinon le matcher compterait le quota comme rempli et les places comme prises ; `pending` = no-op qui conserve les claims d'une vague partielle ; `purchased` refusé) + `inspect_status` pour classer un `UPDATE … RETURNING` vide.
- `src/routes/tickets.rs` + `src/lib.rs`: `POST /api/requests/{match_id}/purchased` et `POST /api/requests/{match_id}/reset` (`ActiveUser`, `204` ; `409 ticket_request_locked` sur transition invalide ; `404 not_found`).
- Frontend: `api.ts` → `markRequestPurchased` / `resetRequest` (erreurs serveur via `apiError`) ; `+page.svelte` met à jour `statuses` après succès ; `TicketRequestModal.svelte` remplace le bandeau de verrouillage par un panneau par statut (`accepted` → « I paid » + « Retry », `failed` → « Retry », `purchased` → confirmation). Après un reset la modale repasse en `pending`, les champs redeviennent éditables et un nouveau Save fonctionne. « Remove request » est masqué sur une demande close.
- Tests: `tests/tickets.rs` 19 → 22 (`mark_purchased_upgrades_an_accepted_request`, `reset_releases_claims_and_returns_to_pending`, `reset_pending_is_a_noop_and_failed_reopens`) ; `tests/routes.rs` 45 → 48 (confirm accepted + idempotence + 401/404, refus pending, reset failed avec claim libéré + no-op pending + refus purchased + 404).
- Docs: CHANGELOG 0.4.0, ce journal. Aucune migration, aucun changement de schéma.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites), `npm run check` (0/0), `npm run build`.

### 2026-11-02 — Notification panier : CTA vers la page du match

- Objectif: le mail de récupération des billets doit renvoyer vers la page du match effectivement pris, et non plus la racine de la billetterie. Choix utilisateur : **CTA principal = page du match**, lien panier en secondaire (fenêtre de paiement 20 min conservée).
- `src/services/channels/alerts.rs`: `CartAlert` gagne `match_link` (URL de la page de revente du match) ; `match_or_cart_link()` sert de repli ; le texte brut et Telegram affichent `🎟️ Voir les billets du match` (principal) puis `🛒 Accéder au panier` (secondaire), le CTA panier disparaissant si le lien est vide ; l'alerte d'échec cite les deux.
- `src/services/channels/mailer.rs`: `{{link}}` = page du match (repli panier puis `#`), nouvelle variable `{{cart_link}}` rendue dans le template ; template par défaut aligné.
- `templates/cart_ready.html`: bouton « Voir les billets du match → » (`{{link}}`) + lien secondaire « accéder à mon panier » (`{{cart_link}}`).
- `src/services/bot/checkout.rs`: `wave_alert` renseigne `match_link` depuis `CheckoutTarget.resale_link` (le lien déjà présent dans le plan, aucun changement de scan/matcher).
- Tests: `alerts` (CTA match + CTA panier, repli et échec), `tests/mailer.rs` (hrefs principal/secondaire), `tests/checkout.rs` (`match_link == target().resale_link`, `cart_link == CART_URL`).
- Docs: CHANGELOG 0.4.0, ce journal. Aucun changement de schéma, de migration ni de frontend.

### 2026-11-01 — Contexte add-to-cart tolérant (pages BigPipe) + diagnostic

- Contexte: sur le banc d'essai basket, le login réussit puis la tentative échoue systématiquement en `MissingContext` (~1 s) ; le dump (une fois le dossier correctement créé) ne servait à rien tant qu'on ne savait pas quelle pièce manquait.
- `bot/parser/src/interface/curl/checkout.rs`:
  - suppression de la structure `serde` stricte `json::Settings` : `parse_drupal_settings` renvoie un `serde_json::Value` et les champs sont lus par pointeur (`/ajaxPageState/libraries`, `/ajaxPageState/theme`, `/ajax/edit-add-to-cart/url`). Une nouvelle clé ou un type inattendu ne casse plus tout le parsing.
  - `extract_action_context(html, fallback_url)`: l'endpoint AJAX n'est plus obligatoire dans les settings — repli sur l'URL produit + `ajax_form=1` (`default_ajax_url`), exactement ce que montrent les captures. `form_build_id` reste requis (sans lui, pas de POST).
  - `context_diagnostic` : le WARN `MissingContext` logge désormais `bytes= settings= ajax_entry= libraries= form_build_id= slider=` — plus besoin du dump pour savoir ce qui manque.
- Tests: parser 78 → 79 (`action_context_falls_back_to_the_product_url` : settings sans `edit-add-to-cart`, endpoint reconstruit, absence de `form_build_id` → `None`, diagnostic cohérent).
- Docs: `dump_backet.md` (ligne de log diagnostique, **chemin du volume de dump** selon le compose — `./data` ou `./data-dev` —, variables à déclarer dans `environment:` pour ne plus les répéter en `-e`, commandes de vérification `echo $CHECKOUT_DUMP_DIR` / `ls /data` / fichier `probe`), README (même précision volume + variable), CHANGELOG 0.4.0, ce journal.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites ; parser 79, lib 78, checkout 17, purchases 18, resale 8).
- Dumps réels (DENAIN, session authentifiée) : les trois tentatives sont `missing_context`. Analyse de `ovalbot_page_*` : la page **contient** tout, mais
  - le `drupal-settings-json` global n'a **aucune carte `ajax`** (seulement `ajaxPageState`, `ajaxTrustedUrl`, `bigPipePlaceholderIds`…) → l'ancienne structure serde stricte échouait ;
  - le formulaire, `form_build_id`, `form_token`, le slider et le listing des packs sont **échappés dans un chunk BigPipe** (`\u0022`), donc invisibles au parseur DOM (d'où le garde de présence sauté) mais lisibles par `extract_hidden_input`/`extract_slider_bounds`.
  - Fixture `fixtures/page_basket_auth.html.gz` (96 Ko → 17 Ko, sans PII vérifiée) + test `action_context_from_the_authenticated_basket_page` : endpoint AJAX reconstruit (`product?ajax_form=1`), `form_build_id` échappé trouvé, slider `32.00/32`, thème `hubber_reference8`, diagnostic `ajax_entry=false form_build_id=true slider=true`.
- Run live 22:27 (image avec le parsing tolérant) : `outcome=post_network` — le contexte est donc construit et le POST tenté, mais l'URL reconstruite depuis le repli (absolue) était préfixée une seconde fois par la base → hôte `billetterie.staderochelais.comhttps`. Fix `absolute_url(base, url)` (base ajoutée seulement pour un chemin relatif), utilisée par `build_add_to_cart_url` et le `Referer` ; test de régression dans `add_to_cart_url_appends_the_wrapper_format` (cas absolu).
- Prochaine étape: rebuild de l'image avec ce code puis relance de la capture basket ; le POST doit partir vers le bon hôte et produire une réponse AJAX (succès ou rejet), désormais dumpée dans les deux cas. Suspect n°1 si rejet : le `form_token` (le navigateur ne l'envoie pas, notre POST l'inclut).

### 2026-11-01 — Dump par tentative d'ajout + `MissingContext` réessayable

- Objectif: pouvoir enquêter sur une tentative d'ajout réelle (succès **ou** échec) sans deviner, et arrêter de clore une demande sur une page BigPipe transitoire.
- `bot/parser/src/interface/curl/checkout.rs`: `CHECKOUT_DUMP_DIR` capture désormais **chaque tentative** via `AttemptDump` (un id partagé par trois fichiers) : `ovalbot_page_<id>.txt` (page réellement reçue), `ovalbot_response_<id>.txt` (réponse AJAX quand un POST a eu lieu) et `ovalbot_attempt_<id>.txt` (pack, tickets, bornes du slider, `outcome`). Issues tracées : `added`, `rejected`, `missing_context`, `pack_absent`, `pack_changed`, `expired_form`, `waiting_queue`, `post_network`. Sans la variable, aucune écriture. Remplace l'ancien `dump_if_enabled` (échecs seulement).
- `src/services/bot/checkout.rs`: `MissingContext` rejoint `is_retryable` — la vague est reportée, la demande reste `pending`, plus d'alerte d'échec. Seul un **login refusé** clôt encore en `failed` (le bras générique restant n'est qu'un filet pour une future variante terminale).
- Tests: parser 76 → 78 (`attempt_dump_writes_page_response_and_metadata`, `attempt_dump_is_a_noop_without_a_directory`) ; `tests/checkout.rs` : `hard_add_failure_marks_failed` devient `missing_context_keeps_request_pending` (1 claim, `pending`, alerte `failed=false`).
- Docs: README (dump : trois fichiers par tentative + issues, création du dossier avec l'uid 10001), procédure de capture `dump_backet.md` (prérequis, demande SQL, lancement Docker/sources, re-déclenchement par purge des offres, analyse, nettoyage), CHANGELOG 0.4.0, ce journal.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites ; lib 78, parser 78, checkout 17, purchases 18, resale 8).
- Reste à faire (session de capture): lancer en réel là où se trouvent les identifiants boutique (le devcontainer n'en a aucun : base locale sans `shop_password_cipher`), `BOT_SPORT=basket BOT_BASKET_MATCH_ID=900001 BOT_BASKET_OPPONENT=DENAIN CART_ENABLED=true CART_DRY_RUN=false CHECKOUT_DUMP_DIR=/data/dumps`, puis analyser les fichiers `ovalbot_*_<id>.txt` pour figer les marqueurs et, si besoin, corriger l'extraction.

### 2026-11-01 — BigPipe : le verdict d'ajout vient de la réponse AJAX, pas de la page

- Contexte: après le fix « packs atomiques », chaque vague finissait en `seat skipped (resale churn)` en ~4-6 s **alors que l'utilisateur réussissait à prendre la place manuellement 3 minutes plus tard**. La capture de son payload a montré les mêmes `pack_id`/`ticket_id` que le plan, et la réponse AJAX d'un ajout réussi a révélé la cause : sur une revente **disponible**, le formulaire add-to-cart, le slider et le listing sont injectés par un **BigPipe lazy builder** (`hubber_resale.product_lazy_builder:addToCartWithResaleForm`+`data-big-pipe-placeholder-id`). Le HTML brut récupéré par curl n'a donc ni `input.hubber-slider-input` ni `div.js-listing-plain[data-json]` → faux `MissingContext` (12:53) puis faux `SeatGone` (17:56 et suivants). Ce n'était pas la course login → POST.
- `bot/parser/src/interface/curl/checkout.rs`:
  - `extract_action_context`: le slider n'est plus obligatoire ; lecture DOM puis **scanner brut** (`extract_slider_bounds`/`attribute_value`) qui accepte aussi la forme échappée `data-min=\u002249.00\u0022` des chunks BigPipe. `MissingContext` ne signifie plus que « settings / url AJAX / form_build_id absents ».
  - `add_pack(..., price_range)`: le garde de présence ne s'applique **que si la page contient un listing** ; sinon les ids du plan (frais, issus du scan anonyme) sont utilisés. Repli `price_slider` sur la plage de prix du pack (les captures montrent `min = max = prix`, ex. `49%2C49`).
  - **Verdict d'ajout** (`pack_added`): succès seulement si la réponse AJAX contient l'id du pack **et** un marqueur live (`added-to-cart`, `is_already_in_cart`, `refreshCartTimeout`, capture du 01/11) ; sinon `SeatGone` — un pack jamais entré au panier n'est jamais claimé.
  - `CHECKOUT_DUMP_DIR` (optionnel) écrit la page ou la réponse AJAX sur échec pour diagnostic ; rien en production par défaut.
- `src/services/bot/checkout.rs`: `CartSession::add_pack` prend `price_range` ; `pack_price_range(seats, pack_id)` calcule le repli (min/max des prix du pack, 2 décimales) ; `RealSession` transmet.
- Entretien: la capture a aussi confirmé `"allow_split":false` dans le JSON des packs (atomicité) et `update_build_id` (le `form_build_id` tourne après chaque POST — notre refetch par pack le gère déjà).
- Tests: parser 72 → 76 (`slider_bounds_are_read_from_bigpipe_markup`, `add_pack_posts_when_the_page_has_no_listing` — page synthétique sans `data-json` + slider échappé, `add_pack_reports_a_rejected_add_as_seat_gone`, `pack_added_reads_the_live_success_response` ; sold-out désormais testé avec verdict POST). Fixtures `add_ok(pack_id)` / `ADD_REJECTED` pour scripter le mock.
- Docs: en-tête du module parser, README (verdict AJAX + procédure « dump mode » avec `CHECKOUT_DUMP_DIR`, en Docker via le volume `./data` et en local), `.env.example`, CHANGELOG 0.4.0, ce journal. Pas de migration, pas de frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites ; parser 76, lib 74, checkout 17, purchases 18).
- Reste ouvert: session boutique chaude (~6 s → ~1,5 s) si la course redevient le facteur limitant, et le nettoyage de la demande de test admin (`DELETE FROM ticket_requests WHERE user_id = 1 AND match_id = 11877;`).

### 2026-11-01 — Packs de revente atomiques : un POST par pack, matcher pack-aware

- Contexte: le run réel de 01:34 planifiait `single taken=1` sur un pack de 2 places (`pack_id=34709`, tickets 50636 + 50639) puis `SeatGone` au refresh. L'utilisateur confirme côté site : **on ne peut pas prendre une place seule d'un pack** — le pack est l'unité de vente, et son payload navigateur (capturé le 01/11) le prouve : tous les tickets du pack partent en une fois, `selected_tickets_34681=50587%2C50590` + `resale_pack_selected=34681`. Notre POST n'envoyait qu'un ticket, structurellement faux pour tout pack > 1.
- `bot/parser/src/interface/curl/checkout.rs`: `add_seat(&SeatId)` → `add_pack(resale_url, pack_id, &[ticket ids])`. `build_add_to_cart_body` joint les ids triés en `selected_tickets_{pack}=t1%2Ct2` (virgule = `%2C`, comme le site). Garde de présence au niveau **pack** : pack absent, composition différente (`same_tickets`, ordre-insensible) ou marqueur `product-not-on-sale-info` → `SeatGone`, jamais un POST tronqué. `Display` de `SeatGone` → « pack no longer present on the resale page ».
- `src/services/bot/checkout.rs`: `CartSession::add_seat` → `add_pack` ; `execute_plan` regroupe les places du plan par pack (`group_packs`, ids triés) → **un POST par pack**, `claim_seat` pour chaque ticket après succès, `added += tickets.len()`, log `checkout: pack added to cart`. Churn/report/terminaison inchangés (le pack entier est sauté ou retenté).
- `src/services/bot/purchases.rs`: le matcher raisonne en packs. Un ticket réclamé (par n'importe qui) retire **tout son pack** du pool ; un pack est éligible seulement si tous ses tickets respectent budget (single) / Pelouse (group) et si sa taille tient dans le quota restant. Décision utilisateur : **un pack plus gros que le quota est ignoré** (une Single 1 place ne prend pas un duo) — jamais de dépassement de commande. Diagnostics enrichis (`N pack(s) priced above it`, `M pack(s) larger than the remaining X seat(s)`, `pack(s) larger than the remaining quota` pour les groupes).
- Tests: parser 70 → 72 (`add_to_cart_body_joins_every_ticket_of_a_pack` sur le pack réel 33853 = 49435+49438 ; `add_pack_reports_a_repacked_pack_as_seat_gone` ; sold-out/expiré/file d'attente renommés en `add_pack_*`). Orchestrateur 16 → 17 (`wave_adds_a_two_ticket_pack_in_one_post` : un seul appel `add_pack`, 2 claims, accepted, alerte 2/2). Matcher : 4 tests unitaires (duo ignoré pour un quota 1, duo pris si le quota couvre, duo pelouse pris entier, pack 3 places refusé quand il reste 1, pack mixte refusé) + 4 intégration (`single_ignores_a_pack_larger_than_the_quota`, `group_takes_whole_pelouse_packs`, `one_claim_takes_the_whole_pack_out`, `group_skips_a_pack_that_does_not_fit_the_remaining_quota`). Fixtures de test: `seat_in(pack_id, ticket_id, …)` + `pack_of(ticket_id)` pour que les places indépendantes aient des packs distincts.
- Docs : README (paragraphe packs atomiques), CHANGELOG 0.4.0, ce journal. Aucune migration, aucun changement frontend.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` (21 suites ; parser 72, lib 74, checkout 17, purchases 18).
- Reste ouvert (hors périmètre) : la **course** détection → login (≈5 s) qui fait perdre les places chaudes ; piste session boutique chaude par utilisateur. Et toujours : le plan cible `user_id=1` tant que la demande de test admin existe (`DELETE FROM ticket_requests WHERE user_id = 1 AND match_id = 11877;`).

### 2026-10-31 — Premier run réel : la page « revente épuisée » devient SeatGone

- Contexte: premier run live (12:53) — login OK, 4 places listées, plan `single taken=1`, puis `checkout add failed: add-to-cart form not found on the resale page` → `MissingContext` → `failed` + alerte. L'utilisateur avait réussi à ajouter ces places manuellement : entre le poll (12:53:04) et le refresh d'`add_seat` (12:53:09), la revente s'était vidée.
- Diagnostic (capture fournie, `page_out_of_stock.html.gz`) : la variante « épuisée » rend `drupal-settings-json` + `form_build_id` + le formulaire add-to-cart, mais **ni** `input.hubber-slider-input`, **ni** blobs `data-json`, et affiche `Aucun billet n'est actuellement disponible` (`div.product-not-on-sale-info`). L'extracteur exigeait le slider → `None` → `MissingContext` (terminale) au lieu de `SeatGone` (churn).
- Fix `bot/parser/src/interface/curl/checkout.rs::add_seat` : le garde de présence des places passe **avant** `extract_action_context`, avec en plus le marqueur `product-not-on-sale-info` → `SeatGone` même si une liste obsolète subsistait. `MissingContext` ne signifie plus que « places listées mais machinerie absente » (évolution du layout). Steps renumérotés, doc `# Errors` alignée.
- Fixture `fixtures/page_out_of_stock.html.gz` (capture live du 31/10, gzip −76 %) + test `add_seat_reads_a_sold_out_page_as_seat_gone` (assert `extract_action_context` = None, aucune place listée, `SeatGone`, aucun POST) ; parser 69 → 70 tests.
- Effet côté orchestrateur : aucun changement, `SeatGone` est déjà « skip + continue / pending ». Le `failed` du run réel se corrige par `UPDATE ticket_requests SET status='pending' WHERE user_id=2 AND match_id=11877;` (pas de retry automatique d'un `failed`).
- Doc : `doc/SQL_HELPERS.md` gagne la procédure complète de réarmement d'une demande `failed` (liste, reset idempotent, vérification) + l'astuce de purge des offres non réclamées pour re-déclencher une vague de test (avec l'avertissement de doublon d'alerte `notify`).
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` verts. `CART_URL` toujours la racine (choix utilisateur).

### 2026-10-31 — Durcissement du checkout avant le premier run réel

- Goal: user asked whether the first dry run was green enough to go live. The logs only proved scan → matching (`checkout disabled (CART_ENABLED): purchase plans logged only`), and a dry run returns before `load_credentials`, so credentials/login/add-to-cart had never been exercised against the real site. Decision: harden the error semantics and the staging signals first.
- `src/services/bot/checkout.rs`:
  - `fn is_retryable(&CheckoutError)` → `SeatGone | WaitingQueue | Network | ExpiredForm`. Only a **refused login** (`CheckoutError::Login`) or a **lost add-to-cart context** (`MissingContext`) now closes a request `failed`; everything else leaves it `pending` for the next new-seats wave, with no alert (a wave that added nothing sends nothing).
  - Login: retryable errors log `checkout login postponed` (debug) and return; add: `SeatGone`/`WaitingQueue` still skip the seat and continue, `Network`/`ExpiredForm` stop the wave quietly (`checkout wave postponed`) — whatever entered the cart is still reported with `failed = false`, and the completion check runs as usual.
  - Dry run now also reads the vault (presence only) and logs `credentials=present|missing|unreadable`, so the staging run validates `SECRET_KEY` + stored shop credentials before any live attempt; `CART_URL` left untouched (user-validated `https://billetterie.staderochelais.com`, no `/fr/basket`).
- `src/main.rs`: when `CART_ENABLED=true` and neither `RESEND_ENABLED` nor `TELEGRAM_ENABLED` is `true`, log a WARN ("cart alerts would be silently dropped") — the no-op transports return `Ok`, so `emailed/messaged` alone is not proof of delivery.
- `bot/parser/src/interface/curl/checkout.rs`: new `SessionJar` RAII guard created at the start of `ShopSession::login` (replaces `Drop for ShopSession`), so a refused/queued/failed login no longer leaks an empty cookie jar in the temp dir (84 stale files observed). Accessor `SessionJar::path()` keeps the curl signatures unchanged.
- Tests: `tests/common` — `RecordingShop.login_outcome: Mutex<LoginOutcome>` (`Accept|Refused|Queue|Network`) replaces `login_fails: bool`, `SeatOutcome::HardFail` split into `ExpiredForm` (retry) / `MissingContext` (terminal) + `Network`; helpers `refusing()` / `unavailable(outcome)`. `tests/checkout.rs` 11 → 16: `expired_form_keeps_request_pending`, `network_error_keeps_request_pending`, `login_waiting_queue_keeps_request_pending`, `login_network_error_keeps_request_pending`, `dry_run_without_vault_stays_quiet` (missing key tolerated), `hard_add_failure_marks_failed` switched to `MissingContext`, completed-wave alert asserts `cart_link == CART_URL`. Parser: `jar_guard_deletes_the_file_on_drop` + the session-drop test adapted to the guard (69 tests).
- Docs: README (`CART_DRY_RUN` row + one sentence on the retry/failed split), CHANGELOG `[0.4.0]`, this journal. No migration, no frontend change.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` (0 warnings), `cargo test --workspace --jobs 2` all green.
- Next: staged live run — `CART_ENABLED=true CART_DRY_RUN=true` (expect `cart checkout enabled cart_dry_run=true` + `checkout dry-run: would add seats … credentials=present`), verify a real channel for the requester, then `CART_DRY_RUN=false` and pay within the 20-minute cart window.

### 2026-10-30 — Phase 4B étapes 4+5 : orchestrateur de checkout + notifications de vague

- Goal: turn the matcher's plans into **real add-to-cart calls in each user's own shop cart**, behind two flags, and tell the user at **every wave** (« X/N places au panier → va payer ») since a cart only lives ~20 minutes. User-validated: SeatGone/WaitingQueue are tolerated churn (skip the seat, request stays `pending`), hard errors mark `failed` (no retry), unreadable credentials skip the plan, and the wave notification ships with the orchestrator (étapes 4 and 5 merged).
- New `src/services/bot/checkout.rs`:
  - `CartShop`/`CartSession` traits (injected in `AppState`) so the orchestrator is testable without the network; `RealCartShop` wraps the blocking parser `ShopSession` in `tokio::spawn_blocking` (login + per-seat `add_seat`, one shop session per plan, plans executed strictly one after the other).
  - `execute_plans(state, target, plans)` → per plan: dry-run gate → credentials (`shop::load_credentials`; `None`/decrypt error = skip, request stays `pending`) → login (refused = terminal `failed` + notification) → seat adds; each success calls `purchases::claim_seat`; `SeatGone`/`WaitingQueue` skip the seat and continue; network/form/context errors stop the wave (terminal `failed`); a wave with zero adds sends nothing; otherwise notification → completion check (`claimed_count >= total` → `accepted`).
  - `CART_URL = https://billetterie.staderochelais.com/fr/basket` is the CTA of every cart notification; `CheckoutTarget {match_id,title,date,resale_link}` carries the encounter.
- `AppState` gains `cart_enabled` (`CART_ENABLED`, default **false**), `cart_dry_run` (`CART_DRY_RUN`, default **true**) and `cart_shop: Arc<dyn CartShop>`; `main.rs` parses the flags via the now-public `bot::env_flag` and logs `cart checkout enabled {cart_dry_run}`. `poll_one` executes the plans only when `cart_enabled` (otherwise an info line says the plans are logged only). Dry-run logs `would add seats` and touches nothing (no login, no POST, no claim, no notification).
- `tickets.rs`: `accept`/`fail` atomic single-shot transitions (`UPDATE … WHERE status='pending' RETURNING`); `purchases.rs`: `PlanCheckout.total` (quota, for progress + completion), `claimed_count(match_id, user_id)`.
- Notifications: `alerts::CartAlert {opponent,date,cart_link,added,total,failed}` with `progress()`, `plain_text()`, house-design `telegram_text()` (🛒/⚠️ line, CTA `Accéder au panier`, 20-minute reminder, HTML-escaped); `Mailer::send_cart_alert` + `templates/cart_ready.html` (Match Day design, `{{opponent}}/{{date}}/{{added}}/{{progress}}/{{link}}`, `#` fallback) + built-in default; `notifications::notify_cart_ready(state, user_id, alert)` → email when `notify_email`, Telegram when `notify_telegram` + linked chat, best-effort per channel, one `cart alert processed` info line.
- Tests: 11 integration (`tests/checkout.rs`, scripted `RecordingShop` fake with per-seat outcomes: dry-run touches nothing, no/rotated credentials skip, completed wave claims+accepts+notifies both channels, partial wave stays `pending` with 2/4, two waves complete a 4-place Group, SeatGone tolerated (1 claim, still pending), hard add failure → `failed` + failed alert showing what's in the cart, login refusal → `failed` + notification, all-seats-gone sends nothing, muted channels get nothing) + 3 `CartAlert` units + 2 mailer transport tests (wave subject/text/HTML + failure subject + `#` fallback) + 2 tickets transition tests (accept once, fail doesn't override a closed request). `tests/common` gained `RecordingShop`/`SeatOutcome` + `RecordingMailer.cart_alerts`; `build_state` keeps cart disabled/dry-run by default.
- Smoke (live): server with `CART_ENABLED=true` starts with `cart checkout enabled cart_dry_run=true`; no open resale seats today so no wave could be exercised live — every path is test-covered. Disposable DB/logs cleaned up.
- Gotchas: `CheckoutError` lives in `parser::interface::curl::checkout` (no re-export from `interface`); the parser's `add_seat` takes `&SeatId` and is blocking, so the real session holds an `Arc<ShopSession>` and clones the [`SeatId`] into the blocking task; `async_trait` on both shop traits.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` (0 warnings), `cargo test --workspace --jobs 2` (21 suites green), `npm run check`/`build` untouched. README/compose/`.env.example` gained `CART_ENABLED`/`CART_DRY_RUN`.
- Next (étape 6): frontend « J'ai payé » button/modal → `accepted → purchased` (plus a `purchased` transition in `tickets`), then étape 7: `doc/specs/phase4b.md`, docs, progressive real-world smoke (`CART_DRY_RUN=true` → 1 Single → 1 Group).

### 2026-10-30 — Phase 4B étape 3 : purchase matcher (Single/Group) + logs debug

- Goal: match the seats currently offered on a match's resale against the pending **buying** requests and emit the checkout plans for the (next-step) orchestrator, with a full diagnostic trail in the logs. Étape 2's frontend bug ride-along fixed: the generic "Failed to save shop credentials" was hiding the server's reason.
- New `src/services/bot/purchases.rs`: `plan_checkouts(pool, match_id, &[Seat]) -> Vec<PlanCheckout {user_id, match_id, kind, seats: Vec<Seat>}>` —
  - SQL `candidate_requests`: `status='pending' AND kind IN ('single','group')` filtered **SQL-side**, `ORDER BY created_at ASC, user_id ASC` (oldest demand wins), joining `users.shop_email` (the cipher itself is only touched later, by the checkout) plus a per-request **claim count** (correlated `ticket_offers` subquery);
  - serving walks candidates oldest-first over a shared availability pool = the listing minus the seats already in someone's cart (`ticket_offers.claimed_by`); every served seat is evicted (`swap_remove`, indices evicted **descending**) so two plans never claim the same seat;
  - **progressive fill** (user-validated revision of the first all-or-nothing draft): a request is a quota — each pass takes `min(unclaimed listing, quota − user's own claims)` seats, one or several per wave, until the order is complete; `single` accepts any category within the per-ticket budget, `group` is the same thing restricted to **Pelouse** (the site's category name, case-insensitive — live log `category=PELOUSE`), pelouse rate so no price match;
  - a request at quota is skipped (`order already complete, waiting for the orchestrator's status update`); no stored `shop_email` → skipped for the pass, stays `pending`;
  - `duo` (data support kept, UI hidden) and `notify` never reach the matcher.
- Migration `0014_add_claimed_by.sql`: `ticket_offers.claimed_by` (`REFERENCES users(id) ON DELETE SET NULL`) — who got the seat into their cart. `purchases::claim_seat(pool, match_id, pack_id, ticket_id, user_id) -> bool` is the atomic winner-takes-all UPDATE (`… AND claimed_by IS NULL RETURNING`), the orchestrator calls it after each successful add-to-cart.
- Logging trail (the point of the étape): `info` `purchase matching: checkout plan {user_id, match_id, kind, taken, claimed}` per served request; `debug` `purchase matching: request skipped ({reason})` per unserved one — reasons carry the numbers: `no unclaimed seat within budget (max 49.00 €, 2 seat(s) priced above it, cheapest on resale 55.00 €)`, `no unclaimed Pelouse seat on the market (need 2 more)`, `no shop credentials stored`, malformed payloads, `order already complete…`; plus `{claimed}/{quota} filled` appended and a `debug` line per un-parsable seat price. Target `ovalbot::services::bot::purchases` — readable off `RUST_LOG=ovalbot=debug`. No new env var.
- Wiring: `poll_one` calls `plan_checkouts` only when `record_offers` reported fresh seats (the durable anti-spam trigger contract); failure → warn, never stops the poll. The plans are decisions only — the orchestrator (étape 4) executes them behind `CART_ENABLED`/`CART_DRY_RUN`.
- Support: `TicketKind::as_str()` added (log fields, mirrors `Role::as_str`).
- Price parsing: `parse_price_cents` handles `49.00`, `59,50`, `1 240,50 €` (last `,`/`.` = decimal separator, digits regrouped before it), padded hundredths; `0`-cents deemed un-parsable (page anomaly, not a free seat). Gotcha: `format!("{x:<02}")` **space**-pads (the `0` after `<` is alignment padding, not a zero fill) → `{x:0<2}`.
- Frontend: `api.ts` gained an `apiError(res, fallback)` helper parsing the server's `{error, message}` body — the shop credentials routes now surface real failure reasons in the modal; Duo radio hidden in `TicketRequestModal.svelte` unless a legacy duo draft is loaded (`{#if kind === 'duo'}`).
- Live-format lock (user-provided 2026-10-29 Bayonne log line: `category=PELOUSE`, `full_name=Tribune PELOUSE • Bloc PELOUSE • Accès PELOUSE • Siège 147`, `price=15.00`, `pack_id=34677`, `ticket_id=50583`): `parse_seat` composition test pins the 4-segment pelouse shape (bloc "PELOUSE", row empty, seat 147, upper-case category preserved), and the matcher test takes that exact seat as a Group **and** a Single candidate — `is_pelouse` handles the upper-case name, `parse_price_cents("15.00")` = 1500.
- Tests: 13 matcher units (price shapes + rejects, pelouse case-insensitivity, quota caps + remaining over claims, progressive group, credentials-skip both kinds, budget respect + priced diagnostic reasons, "need N more" reasons, consecutive plans never share seats — gotcha: fixture seats must differ by `id.ticket_id` or an equality assert can pass vacuously — and the live pelouse seat) + 14 integration (`tests/purchases.rs`: planned single, progressive fill over claims, fully-claimed skipped, other users' claims shrink the pool, oldest-credentialed-wins on contested seats, one-seat contest, notify/duo never planned, non-pending excluded, 3-wave group fill via `claim_seat`, group ignores non-pelouse, group without creds, contested groups across waves, `claim_seat` atomicity, quiet no-candidates pass). `created_at` determinism via a `retime` fixture helper; offers seeded through an `offered()` helper mirroring `record_offers`/`claim_seat`.
- Smoke: the live log proves the pipeline sees real seats again (Bayonne pelouse above) — the matcher itself still hasn't run against an open resale (no seats when this entry was written; all paths covered by tests). The format is henceforth regression-locked.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` (0 warnings — fixed 3 stale doc links: 2 from étape 2's crypto/shop headers), `cargo test --workspace --jobs 2` (20 suites green), `npm run check` (0/0) + `npm run build`.
- Next (étape 4): orchestrator `src/services/bot/checkout.rs` — semaphore 1 checkout at a time, `ShopSession::login` + `add_seat` sequence (Group = N POSTs in one session, tokens re-synced between POSTs), `claim_seat` after each successful add, **notification per wave** (« X/N place(s) au panier → va payer », the 20-minute cart window makes each wave actionable) — email + Telegram, atomic SQL claim on success, statuses `accepted` on completion / `failed` on a terminal add failure (notifying what is actually in the cart), flags `CART_ENABLED` (default false) / `CART_DRY_RUN` (default true).

### 2026-10-30 — Phase 4B étape 2 : per-user encrypted shop credentials

- Goal: users can store their billetterie (shop) credentials so the Phase 4B checkout ([`ShopSession::login`](bot/parser/src/interface/curl/checkout.rs), étape 1) can act in their own basket. Encrypted at rest, per user, set/cleared from the frontend. No checkout wiring yet (étape 3–4).
- New `src/common/crypto.rs`: `SecretKey` (`from_passphrase` — SHA-256 of the `SECRET_KEY` passphrase → AES-256 key; `from_env` treats an absent **or blank** passphrase as no key, since compose sets `SECRET_KEY: ${SECRET_KEY:-}` — an empty source would silently be a publicly derivable key), free fns `encrypt`/`decrypt` — AES-256-GCM, fresh 12-byte random nonce per call, storage format `hex(nonce) || hex(cipher+tag)` (nonce split at 24 hex chars). `aes-gcm 0.10` + `sha2 0.10` added; NOTE: `Nonce::from_slice` is deprecated in this generic-array generation → build `<[u8; 12]>::try_from(vec)` and pass `&Nonce::from(arr)`. 7 unit tests (roundtrip, per-call nonce freshness, hex shape, wrong key / tampered tag, malformed storage, derivation distinctness).
- Migration `0013_add_shop_credentials.sql`: `users.shop_email` + `users.shop_password_cipher` (both `TEXT` NULL). `User` model gains both fields (cipher never serialized), `UserView` gains `shop_email: Option<String>` (mirrors the Telegram pattern: the memorable identifier is readable back by its owner, the secret never is) → all 6 `query_as::<User>` SELECTs updated (routes/auth, routes/admin ×2, services/auth, services/waitlist, plus the one in the waitlist **test** that hand-writes the SELECT — `ColumnNotFound` there was the last failure).
- New `src/services/accounts/shop.rs`: `ShopCredentials {email, password}` (decrypted), `set_credentials(pool, user_id, email, password, key: Option<&SecretKey>)` (encrypts then UPDATEs; `None` key → `AppError::ShopCredentialsUnavailable`, fail-closed: nothing half-stored), `load_credentials(...)` → `None` when unset, decrypt-mismatch → `AppError::Crypto` (500 internal — a rotated `SECRET_KEY` simply cannot read old ciphers), `clear_credentials` (both NULL). Routes-level validation: non-blank email containing `@`, non-empty password ≤ 1024 → else `AppError::InvalidShopCredentials` (400).
- `AppError` gain `InvalidShopCredentials` (400), `ShopCredentialsUnavailable` (503 `shop_credentials_unavailable`), `Crypto(#[from] CryptoError)` (internal 500). `AppState` gains `shop_key: Option<SecretKey>`, built in `main.rs` from `SECRET_KEY` with a WARN when absent. Routes `src/routes/shop.rs`: `PUT /api/shop/credentials` (ActiveUser, validates + encrypts, 204) / `DELETE` (clears, idempotent 204); wired in `lib.rs` on one path.
- Frontend: `UserView.shop_email` in `types.ts`, `setShopCredentials`/`deleteShopCredentials` in `api.ts`, new `ShopCredentialsModal.svelte` (email prefilled from `/api/me`, password always starts empty with a "retype to change" placeholder, email/password inline validation gating Save, "Remove credentials" only when configured, `invalidateAll()` refresh) + a "Bot billetterie account" card on the home page showing the connected email or the pitch. Success/error notices are a separate `.field` block like the Telegram modal.
- Gotchas: `tests/common` gained `build_state` (single constructor) + the `shop_key: Some(...)
 test default`, `test_state_without_shop_key` for the 503 test; `tests/notifications.rs` builds `AppState` directly and needed the new field too. Local smoke helpers must wrap the session token as `format!("session={...}")` (raw token in the `Cookie` header → silent 401).
- Smoke (live): `SECRET_KEY=...` → PUT 204 (me exposes `shop_email`, no `password`/`cipher` field anywhere in the JSON), DB row = hex cipher (`86` chars for a 15-byte password), second PUT replaces in place, invalid email → 400 `invalid_shop_credentials`, DELETE 204 ×2 → `shop_email: null`; without `SECRET_KEY` → WARN at startup + `503 shop_credentials_unavailable`; with a *rotated* key → PUT works again (the new key takes over; old ciphers become undecryptable — the vault is re-savable by the user, no fail-2xx). Disposable DB and logs cleaned up.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (19 suites green, +12 shop tests: 7 service — roundtrip/replace/clear/rotated-key/no-key write/read — and 5 route), `npm run check` (0/0) + `npm run build`. README/compose/`.env.example` gained the `SECRET_KEY` row (generate with `openssl rand -base64 48`).
- Next (étape 3): matcher `src/services/bot/purchases.rs` (Single ≤ max_price_cents; Group ≥ N pelouse via `SeatComposition.category`; excludes `kind IN ('notify','duo')` at SQL level; oldest `created_at` wins on a contested seat; no credentials → skip + debug log) + hide the Duo radio in the request modal.

## Project

Ticket resale bot for Stade Rochelais home games + a simple website (2 pages).
Stack: Rust/Axum (backend) + SvelteKit (frontend) + SQLite. Hosted on a Raspberry Pi (arm64) via Docker Compose. The bot (Phase 4) will be integrated last.

## Structure

- `src/` : Rust backend — Axum server (`main.rs`) + CLI (`bin/create_admin.rs`).
  - `src/common/` : foundations (`error`, `models`, `time`, `db`, `crypto`).
  - `src/services/` : business + integrations, en sous-groupes — `accounts/` (`auth`, `waitlist`, `email`), `channels/` (`mailer`, `telegram`, `alerts`), `bot/` (`mod` = scan loop, `matching`, `purchases`, `checkout`, `resale`) + racine (`notifications`, `tickets`, `calendar`, `state`).
  - `src/routes/` : HTTP layer (Axum handlers), one file per resource (`admin`, `auth`, `calendar`, `notifications`, `shop`, `telegram`, `tickets`).
- `migrations/` : SQL migrations (sqlx).
- `frontend/` : SvelteKit (Svelte 5, `adapter-static`).
- `doc/specs/` : specifications (`cdc.md`) + per-phase specs (`phase1.md`).
- `Dockerfile` + `docker-compose.yml` : deployment (arm64 image published on GHCR).

## Commands

- Server : `cargo run --bin ovalbot`
- Create admin : `cargo run --bin create_admin -- --email <email> --password <pwd>`
- Tests : `cargo test`
- Lint : `cargo fmt --check && cargo clippy --all-targets -- -D warnings`
- Frontend : `cd frontend && npm run dev` / `npm run build`
- Devcontainer : `devcontainer up --workspace-folder .` puis `devcontainer exec --workspace-folder . zsh`

## Conventions

- Documentation: every function (pub and private) carries a rustdoc `///` comment — with `# Arguments` / `# Returns` / `# Errors` / `# Panics` sections when relevant — every struct/enum gets a doc line (fields where it clarifies), and every module opens with a `//!` header. Local variables stay uncommented unless non-obvious. Keep docs factual and short; comments stay in English.
- Unit tests are mandatory for every business function implemented.
- Code and comments are written in English.
- Section separators use plain `//` comments (never `///`, reserved for doc comments that attach to the next item).
- Test functions get a one-line `//` intent comment when their name alone doesn't tell the story.
- Axum 0.8 : path params use `{id}` (not `:id`).
- Cookies : `axum-extra` (feature `cookie`).
- Migrations : `sqlx::migrate!()` embedded at runtime + `sqlx-cli` (sqlite) in dev to create files.
- SQL : runtime-checked `query`/`query_as` for Phase 1.

## Journal

### 2026-10-29 — Phase 4B étape 1 : checkout module (`bot/parser`)

- Goal: Étape 1 du plan Phase 4B (panier automatique, périmètre v2 = Single + Group, Duo Hors périmètre) — re-implémenter from scratch le login boutique + l'ajout au panier Drupal AJAX, retirés de l'import 2026-10-19. Référence : `telescrap-sr/crates/parser/src/interface/curl/web.rs`. Isolé : le scan passif ne l'appelle jamais.
- New `bot/parser/src/interface/curl/checkout.rs` (exported via `curl/mod.rs`):
  - `SHOP_BASE` constant; `extract_form_build_id` / `extract_form_token` (both plain-HTML and `\u0022`-escaped variants, shared `extract_hidden_input` finder); `extract_action_context(html) -> Option<ActionContext>` — `drupal-settings-json` (`edit-add-to-cart` url, `ajaxPageState.libraries`/`theme` w/ `hubber_reference8` fallback) + slider `data-min`/`data-max` + form ids; requires form_build_id, tolerates an ABSENT form_token (anonymous captures — verified on the fixture: `user.uid: 0`).
  - `ShopSession::login(base, email, password)`: temp cookie jar (`/tmp/ovalbot_sr_session_{pid}_{nanos}.jar`), GET login page → email step (`op=Continuer`, `/register` in response => unknown account) → password step (`op=Se+connecter` — HTTP failure tolerated, only the basket tells the truth) → basket verification (`user-logged-in` || `Se déconnecter`). No raw email in logs (PII).
  - `ShopSession::add_seat(resale_url, seat)`: fresh page fetch (waiting-queue via the existing `is_waiting_queue`) → context rebuild → seat presence guard via the new `parse_seat::parse_pack_ticket_ids` → exact POST body of the reference (`selected_tickets_{pack}={ticket}`, `resale_pack_selected`, `price_slider=min,max`, `hubber_resale_add_to_cart_form`, triggering element `add_pack`, `ajax_page_state` replay) → XHR header set of the site frontend (`X-Requested-With`, `Accept`, charset UTF-8) → "périmé"/`alert-danger`+`formulaire` rejection markers → `ExpiredForm`. HTTP ≥ 400 → `Network` (stricter than the reference, which ignored status codes).
  - `CheckoutError` (manual Display + `Error`): `Network`, `Login`, `MissingContext`, `SeatGone`, `ExpiredForm`, `WaitingQueue` — `SeatGone`/`WaitingQueue` are retry-later, the others end the attempt.
  - `Drop for ShopSession` deletes the jar file (login failures never leak it).
- New `parse_seat::parse_pack_ticket_ids(html) -> Vec<(u64, Vec<String>)>` (pack identity extraction, same selectors/JSON structs as the seat parser — single source of truth for the `data-json` blobs) + 2 tests.
- Tests (19 checkout): extraction (fixture URLs: real `form-H49A…`, slider 44.00/59, theme `hubber_reference8`, empty token), urlencode, exact POST body/url/headers, and mocked transport via a std `TcpListener` sequenced mock (one canned response per connection, records method+path+body) gotcha: curl sends `Expect: 100-continue` for bodies > 1 KB (the replayed `libraries` string!) — the mock must answer the 100 preamble or curl stalls 1 s. Login success (4 requests, order + bodies asserted), basket-anonymous failure, unknown account, queue, network, add OK (POST body carried seat/pack/slider/`X-Requested-With`), ExpiredForm, SeatGone (no POST sent), queue during add, jar deleted on drop.
- Verified: `cargo test -p parser` 67 green (19 new checkout tests + 2 pack-id tests), `cargo fmt`, `cargo clippy -p parser --all-targets -D warnings` green; full `cargo test --workspace --jobs 2` green (18 suites) + workspace clippy green.
- Next (étape 2): per-user encrypted shop credentials (AES-GCM + `SECRET_KEY`, migration `0013`) + `PUT/DELETE /api/shop/credentials` + frontend modal; then matcher (Single/Group) and orchestrator behind `CART_DRY_RUN=true`.

### 2026-10-26 — Multi-arch Docker images (amd64 + arm64)

- Goal: publish deploy images for both `linux/amd64` (a new x86_64 machine joins the fleet) and `linux/arm64` (the Raspberry Pi) — one tag set, Docker resolves the architecture automatically, zero change for consumers. Planned in conversation, option validated by the user: **native per-arch builds + manifest-list merge** (QEMU was rejected: emulated Rust release builds are slow).
- `deploy.yml` rewritten, two jobs:
  - `build` (matrix): `linux/amd64` on `ubuntu-24.04` and `linux/arm64` on `ubuntu-24.04-arm` (native runners — no cross-compile slowdowns). Each pushes **by digest only** (`push-by-digest: true`, no tags attached — tagging is the merge job's job), `outputs: type=image,name=<IMAGE_NAME>,push=true`, per-arch GHA cache scope (`ovalbot-amd64` / `ovalbot-arm64`), and uploads its digest as a 1-day artifact (`digests-<amd64|arm64>`; `PLATFORM_PAIR` derived from `matrix.platform` by replacing `/` with `-`).
  - `merge` (needs: build, on `ubuntu-24.04`): download-artifact (`pattern: digests-*`, `merge-multiple: true`), `metadata-action` with the **verbatim old tags config** (`type=semver,v{{version}`, branch tag `enable`d off main/master, raw `latest` on main/master) then one `docker buildx imagetools create $(tags via DOCKER_METADATA_OUTPUT_JSON jq) $(printf name@sha256:%s over the digest files)` — regular tags (v*, latest, branch) now point at a multi-arch manifest list. Inspect step targets the **first** metadata tag (not `latest` — branch runs have no `latest` tag).
- Untouched by design: `Dockerfile` (nothing arch-specific; `libcurl4-openssl-dev`/`libssl3`/`libsqlite3-dev` exist on amd64), `ci.yml` (dev-container lint/test/build, no image publishing), `docker-compose.yml` (no `platform:` pin needed anywhere), tag semantics (identical to before).
- Actions versions kept as already pinned (`checkout@v5`, `setup-buildx@v4`, `login@v4`, `build-push-action@v7`, `metadata-action@v6`); `upload-artifact@v4` / `download-artifact@v4` (the `pattern`+`merge-multiple` pair exists in v4).
- README: deployment intro now states images are amd64+arm64 and prerequisites accept x86_64 hosts.
- Verified: YAML parsed (`npx js-yaml`), matrix/jobs structure checked. **CI not yet exercised live** — first `workflow_dispatch` (or tag) run: expect 3 green jobs; then `docker manifest inspect ghcr.io/<owner>/ovalbot:<tag>` lists both platforms; pull on the new x86_64 machine (`uname -m` = x86_64) and non-regression on the Pi.
- Notes: the amd64 GHA cache scope is cold on the first run (arm64 scope reused as-is); `IMAGE_NAME` is a top-level env (`ghcr.io/${{ github.repository_owner }}/ovalbot` — owner must stay lowercase for GHCR, as today).

### 2026-10-24 — Legal footer pages (mentions légales / privacy / terms)
- Goal: publish the legally required pages (LCEN mentions légales + GDPR privacy policy for a French site that collects email/password/telegram_id/ticket requests) and standard CGU, all linked from a footer.
- Pages (English copy per user choice, editor status = private individual): `/legal-notice` (LCEN structure — publisher, publication director, hosting, nature of the service; explicit "not affiliated with Stade Rochelais, does not buy/sell/resell" wording), `/privacy` (data collected: email, Argon2id-hashed password, session cookie, telegram chat id, notify prefs, ticket requests, waitlist status; purposes/legal bases; retention incl. 30-day sessions — checked against `SESSION_DAYS = 30` in `routes/auth.rs`, not assumed; third parties: Resend + Telegram Bot API; rights + CNIL recourse; single strictly-necessary session cookie → no consent banner), `/terms` (pure alerting service: never buys/sells/takes commission/no payment processed — user-confirmed scope, so the service is outside the 2022 secondary-ticketing intermediary regulation; purchase responsibility on the user via the club's official site, indicative links disclaimer, personal use, as-is availability, independence, account deletion, French law).
- New `frontend/src/lib/components/LegalPage.svelte` (Svelte 5 snippet-based shell: card + title + optional "last updated" + children) — legal typography (`h2` separators, `dl` definitions, `mark.placeholder` = yellow-highlighted `[...]` placeholders matching the theme) is scoped CSS inside it. Placeholders visibly marked to fill before going live; `/legal-notice` opens with an info alert reminding to replace them.
- Routes are `+page.svelte` only (no `+page.ts`): they inherit `ssr=false, prerender=false` from the root `+layout.ts` and are served by `adapter-static`'s `index.html` fallback like the other SPA pages — nothing to change in Axum (`ServeDir` + index fallback already handles it).
- Footer: replaced the fixed `.version` badge in `+layout.svelte` with a real `<footer class="site-footer">` (`Legal notice · Privacy policy · Terms of use · vX.Y.Z` from the existing `version` load, version pushed right). `.version` CSS block replaced by footer styles in `app.css` (border-top, muted links, wraps on mobile).
- Verified: `npm run check` (0 error / 0 warning), `npm run build` green (legal pages present in the client bundle), `npm run preview` smoke — `/`, `/legal-notice`, `/privacy`, `/terms` all `200` over the SPA fallback.
- Remaining (user, not code): fill the `<mark class="placeholder">[...]` values (identity, email, host) and delete the draft note in `/legal-notice`; optional legal review of the resale-related wording.

### 2026-10-24 — Seats-alert email: columnless seat rows (Apple Mail regression fix)
- Symptom (user screenshot, Apple Mail iOS dark mode): the price column rendered **one character per line** ("3 8 - 5 0 €" stacked vertically), misaligned above its label row, with the row heights blown up. The 2026-10-24 "responsive" fix (`price cell width="1%" + nowrap`, label `width="99%"`) made it worse: Apple Mail honored the `1%` width but dropped the `nowrap` hint → the price column shrank to ~1 character and per-character wrapping won over the no-break constraint. Lesson: on mobile Apple Mail, `width` attributes are honored but wrap-discrimination is not — a two-column 99%/1% split with a nowrap-last-column contract can never hold.
- Fix (user-validated "no columns at all"): `seat_html_row` now emits **one full-width `<tr>` per seat, one `<td>`, zero columns** — bold ticket line `🎟️ {bloc} <span #FFD500>— {price} €</span>` (single text flow) + optional gray `<p>` position line ("Rang {row} · Siège {n}"). Nothing left for a client to narrow: too-long labels wrap at word boundaries, the price can never land in its own 1%-wide column. Guard asserted in tests: `!contains("width=\"")` + `!contains("nowrap")`.
- Doc comments rewritten (row-pair wording gone), including a hard rule in `seat_html_row`'s doc: **extension/redesign must not reintroduce multi-column tables here**. `tests/mailer.rs` transport assertions unaffected (they check the same strings in the new single-flow line). `defaults()` template untouched (it already wraps `{{seats_html}}` in a `width="100%"` presentation table).
- Preview rendered to `/tmp/seats_alert_preview.html` (fixture seats incl. the screenshot's "38-50" price) for an Apple Mail sign-off before sending any real alert.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` all green (18 suites: 44 lib incl. 2 reworked alerts tests, 7 mailer, 12 notifications, 45 routes, 17 tickets, 61 parser, 34 calendar).
- Remaining: get a real end-to-end Apple Mail confirmation on the next open-resale alert.

### 2026-10-19 — Documentation campaign (lots 1–4)
- Goal: a newcomer can understand the codebase by reading it — every function/struct/module documented, English only, no behavior change.
- Convention adopted (see Conventions): rustdoc `///` on every fn (incl. private, `# Arguments`/`# Returns`/`# Errors`/`# Panics` when relevant), `///` on structs/enums/fields where it clarifies, `//!` module headers, plain `//` for intent lines and one-liners on tests when the name doesn't suffice. "No superfluous comments" relaxed accordingly.
- Lot 1 foundations: `src/common/{error,models,time,db}.rs` (AppError → HTTP mapping policy, User/Session/UserView field semantics, RFC 3339 helpers incl. the fail-closed `is_past`, pool with FKs + 5-conn cap), `src/lib.rs` (`app` route map), `src/main.rs` (6-step startup order), `bin/create_admin.rs`.
- Lot 2 services: `auth` (3 extractors + password/session helpers), `calendar` (cache/locking, sync diff contract, Team/MatchView), `notifications` (fan-out flow, single-fire, per-channel gating), `waitlist`, `email`, `state`, `mailer` (trait/Resend/Noop, templates, `render` placeholders, best-effort `send_welcome_if_unsent`), `telegram` (client, link-token flow, webhook structs), `tickets` (input bounds, kind→columns flattening, status lifecycle, RemoveOutcome — the TicketKind/TicketStatus/TicketRequestView docs were initially lost to a failed edit and reapplied), `matching` (Display + test helpers), plus all `routes/*` handlers (endpoint one-liners with status/error contracts).
- Lot 3 `calendar` crate: `Event`/`MatchStatus` (LNR stable id!), `Change`, `TeamType`/`Team`, `WebPageFetcher` (`fetch_html`, 404-terminates-pagination), `MatchDate` internals (`month_number`, `normalize`), `LnrParser` (parse_rules, pagination, `build_team`), `EventParser` trait.
- Lot 4 `bot/parser`: misplaced `///` module docs converted to real `//!` headers (`match_manager`, `parse_match`, `parse_seat`, `parsers`, `club`, `club_manager`); all `mod.rs` files got headers; seat `json` deserialization structs documented; trait impl delegates get one-line docs; `Proxy`, `WebClient::new`/`set_proxy_mode` documented. Test-only `//` intent lines partially added (descriptive test names left as-is — full test-comment pass deferred).
- Gotchas fixed along the way: doc lines stranded between `use` statements and after `#[tokio::main]` (needed an attribute-aware survey script — the naive prev-line detector false-positives on `#[derive]`), `//!` after `pub mod` in `lib.rs` → E0753, unused import + stray empty `impl` cleaned up.
- Verification: `cargo fmt --check` green, `cargo clippy --workspace --all-targets -- -D warnings` green, `cargo doc --no-deps` 0 warnings (fixed 3 broken intra-doc links to private items), `cargo test --workspace --jobs 2` all green (17 suites).
- Remaining (noted, not done): `#![warn(missing_docs)]` guard lot + full test-intent pass (both deferred deliberately).

### 2026-10-07 — Planning & CI/CD
- Moved specs to `doc/specs/` + logo to `doc/assets/`.
- Stack frozen : Axum 0.8.x, sqlx 0.9, argon2 0.6 (Argon2id), Svelte 5, Docker Compose arm64.
- CI/CD : `ci.yml` (lint + test + build, all branches) + `deploy.yml` (`v*` tags → GHCR).
- Language : site, code and comments are English-first.
- Remaining : backend scaffolding (deps, migrations, routes, `create_admin`) + SvelteKit frontend.

### 2026-10-07 — Phase 1 backend scaffolding (done)
- Dependencies added : sqlx 0.9, argon2 0.6 (Argon2id), axum-extra 0.12 (cookie), serde, tower, tower-http, thiserror, time, hex, rand.
- Migrations : `users`, `sessions`.
- Modules : `models`, `error`, `state`, `db`, `auth` (+ `AuthUser`/`AdminUser` extractors), `waitlist`, `email`, `time`, `routes` (auth/admin).
- Binaries : `main` (server) + `create_admin` (CLI).
- Endpoints : register, login, logout, me, version, admin users (list/activate/delete).
- Tests : 9 unit + 1 integration (`sqlx::test`), `cargo test` green, clippy `-D warnings` green.
- Note : argon2 0.6 uses the new `password-hash` 0.6 API (`hash_password` auto-generates salt).
- Remaining : SvelteKit frontend + static serving in Axum.

### 2026-10-07 — Phase 1 frontend (done)
- Axum now serves the built frontend : `tower-http` `fs` feature + `ServeDir`/`ServeFile` SPA fallback to `index.html` (`STATIC_DIR` env, default `frontend/build`, `ENV STATIC_DIR=/app/static` in Docker). `tokio` gained the `fs` feature.
- SvelteKit scaffolded in `frontend/` : Svelte 5 + `adapter-static` (SPA, `ssr = false`, `fallback: 'index.html'`), Vite 6 with `/api` dev proxy → `:3000`.
- Routes : `/login`, `/register`, `/` (home: active vs waitlist), `/admin` (list/activate/delete). Auth via `/api/me` in root `+layout.ts`; client-side route guards with `redirect()`.
- Shared : `src/lib/api.ts` (typed client), `types.ts`, `format.ts`. Global `app.css` (yellow `#FFD500` / black, mobile-first). Discreet version badge from `/api/version`.
- Verified : `npm run build` + `svelte-check` green; end-to-end smoke test (static serving + full auth flow) OK.

### 2026-10-07 — CI devcontainer build hardened
- `ci.yml` build failed on a transient network error fetching `sudo` from `security.ubuntu.com` (HTTP 80 timeout).
- `.devcontainer/Dockerfile` : `apt-get install` now retries up to 5x (15s pause); added `curl --retry` to the rustup and NodeSource download steps.

### 2026-10-07 — Rust LSP fixed (rust-analyzer)
- Symptom : `gd` in Neovim returned "No results found for `lsp_definitions`"; rust-analyzer started but failed to load the workspace.
- Root cause : `CARGO_HOME=/usr/local/cargo` (root-owned, empty registry) → `cargo metadata` → `Permission denied`; plus `rust-src` missing (minimal profile).
- Fix : `.devcontainer/Dockerfile` adds `rust-src` component + `cargo fetch` prefetch; `.devcontainer/entrypoint.sh` chowns `/usr/local/cargo` to the runtime user.

### 2026-10-08 — Phase 1.5 welcome email (done)
- Spec : `doc/specs/phase1.5.md`. Goal: send a welcome email on every transition to `active` (direct register, auto-promotion, manual activation).
- Provider : **Resend** via HTTP API (`POST https://api.resend.com/emails`), `reqwest` (rustls, no openssl) + `async-trait`.
- New module `src/mailer.rs` : trait `Mailer`, `ResendMailer`, `NoopMailer`, `from_env()`, `send_welcome_if_unsent()` (best-effort + dedup).
- Migration `0003_add_welcome_email_sent_at.sql` : `users.welcome_email_sent_at` (anti-doublon). `User` model updated, all `query_as::<_, User>` SELECTs now include the column.
- `AppState` gains `mailer: Arc<dyn Mailer>`; `promote_next_waiting` now returns `Option<User>` (was `Result<()>`) so the caller can send the email.
- Env vars : `RESEND_ENABLED` (default `false` → Noop), `RESEND_API_KEY`, `RESEND_FROM`. Added to `docker-compose.yml`.
- Tests : 2 new mailer unit tests (dedup + failure leaves marker unset) → `cargo test` 12 green, clippy `-D warnings` + `fmt --check` green.
- Remaining (later) : final email copy (subject/body placeholders), verified domain in Resend.

### 2026-10-10 — Phase 3 match scheduling alerts (done)
- Spec : `doc/specs/phase3.md`. Goal: per-match email alert when a match flips `Tbd → Scheduled` (any of the 14 teams).
- Migration `0004_create_match_notifications.sql` : `(user_id, match_id, created_at)`, PK `(user_id, match_id)`, `ON DELETE CASCADE`.
- `CalendarService::sync()` now returns `Vec<Change>` (captures old snapshot, `calendar::diff(old, new)`). Crate `calendar` gained 2 `diff` edge-case tests.
- `mailer` : `Mailer` trait + `send_match_alert` (`MatchAlert { team, opponent, kickoff }`), `ResendMailer`/`NoopMailer` updated (refactored shared `send()`).
- New module `src/notifications.rs` : `subscribe`/`unsubscribe`/`list_for_user`/`process` (emails subscribers then deletes rows).
- Endpoints : `GET /api/notifications`, `POST`/`DELETE /api/notifications/{match_id}` (extractor `ActiveUser`).
- `main.rs` : background sync loop now calls `notifications::process` on the returned changes.
- Frontend : bell toggle (SVG inline + `title` tooltip) on `Tbd` match cards, card switched `<button>` → `<div>`.
- Verified : `cargo test` 19 green (18 unit + 1 integration), calendar crate 25 green, clippy `-D warnings` + `fmt --check` green, `npm run build` + `npm run check` green.

### 2026-10-12 — Fix wrong match in scheduling alerts (unstable match id)
- Bug : a user received an alert for « Montpellier vs LOU » instead of « Stade Rochelais vs Bayonne ». Root cause: `Event.id` was **positional** (`(journée-1)*7 + index`) and `calendar::diff` matched on id only, so after LNR reordered the journée the same id pointed to another fixture → wrong email (and wrong subscription lookup).
- Fix : `Event.id` is now the **LNR match id** (segment of the `feuille-de-match/.../{id}-...` link, present on every row incl. `Tbd`). Type widened `u16 → u32` (`Event`, `Change::Scheduled`, `MatchView`, `process_one`). Positional id kept only as fallback when the link is absent (offline fixtures).
- `calendar::diff` now also requires the previous and current events to be the **same match** (same `team.id`/`opponent.id` slugs) before emitting `Tbd → Scheduled`.
- Migration `0005_clear_match_notifications.sql` : wipes stale positional subscriptions (test phase, no corrective email sent).
- Fixtures `lnr.html`/`lnr_played.html` gained `feuille-de-match` links; new tests: id extraction, positional fallback, diff id-reassignment guard.
- Verified : `cargo test --workspace` green (51 passed, 1 ignored), clippy `-D warnings` + `fmt --check` green.

### 2026-10-14 — Telegram notifications (done)
- Goal: match alerts delivered via Telegram **in addition to** email. Account linking uses a **bot deep-link + webhook**, never manual ID entry.
- Migration `0006_add_telegram_id.sql` (`users.telegram_id TEXT`) + `0007_create_telegram_link_tokens.sql` (partial unique index on `telegram_id`, `telegram_link_tokens` table with `ON DELETE CASCADE`).
- New module `src/telegram.rs` : trait `Telegram` (+ `NoopTelegram`), `TelegramClient` (reqwest POST `sendMessage`), `from_env()`/`config_from_env()`/`register_webhook()` (startup `setWebhook`), `Update::start_token()`, constant-time `secret_matches()`, `create_link_token`/`consume_link_token`/`unlink`, `deep_link`. Link tokens are single-use, 15 min TTL.
- `models` : `User.telegram_id`, `UserView.telegram_linked` (raw chat id never exposed). All `query_as::<_, User>` SELECTs updated.
- `AppState` gains `telegram: Arc<dyn Telegram>` + `telegram_config: TelegramConfig`.
- Endpoints (`src/routes/telegram.rs`) : `POST /api/telegram/link` (`ActiveUser`, returns deep link), `DELETE /api/telegram/link` (unlink), `POST /api/telegram/webhook` (public, verifies `X-Telegram-Bot-Api-Secret-Token`).
- `notifications::process_one` now dispatches email **and** Telegram per subscriber.
- Registration form: removed the manual Telegram ID field (linking happens post-login from the home page).
- Env vars : `TELEGRAM_ENABLED`, `TELEGRAM_BOT_TOKEN`, `TELEGRAM_BOT_USERNAME`, `TELEGRAM_WEBHOOK_URL`, `TELEGRAM_WEBHOOK_SECRET` (added to README, `.env.example`, `docker-compose.yml`).
- Verified : `cargo test --workspace` green (6 new telegram tests), clippy `-D warnings` + `fmt --check` green, `npm run check` + `npm run build` green.

### 2026-10-14 — Notification settings modal (per-channel prefs)
- Goal: let users pick which channel receives match alerts (email and/or Telegram), from a modal.
- Migration `0008_add_notification_prefs.sql` : `users.notify_email` / `users.notify_telegram` (`INTEGER NOT NULL DEFAULT 1`).
- `models` : `User` + `UserView` gain both flags ; all `query_as::<_, User>` SELECTs updated.
- Endpoint `PUT /api/notifications/settings` (`ActiveUser`, `src/routes/notifications.rs`) → `notifications::update_settings` (updates both booleans). Initial values come from `/api/me`.
- `notifications::process_one` now fetches `notify_email`/`notify_telegram` per subscriber and gates each channel (both can be muted → user receives nothing). Welcome email unchanged.
- Frontend `+page.svelte` : Telegram card replaced by a **Notification settings** button opening a native `<dialog>` modal (connect/disconnect Telegram + email/Telegram toggles, explicit **Save**, no autosave). `api.ts` gains `updateNotificationSettings`, `types.ts` gains the flags. `invalidateAll()` refreshes `data.user` after save/connect.
- Verified : `cargo test --workspace` green (3 new notification tests), clippy `-D warnings` + `fmt --check` green, `npm run check` (0 warning) + `npm run build` green.

### 2026-10-14 — Layered `src/` reorg (`common/` + `services/`)
- Goal: separate the foundations and the business/integration layer from the HTTP layer, and remove the `telegram.rs` vs `routes/telegram.rs` naming ambiguity.
- `git mv` foundations to `src/common/` : `db`, `error`, `models`, `time`.
- `git mv` services to `src/services/` : `auth`, `calendar`, `email`, `mailer`, `notifications`, `state`, `telegram`, `waitlist`.
- `src/routes/` untouched. `lib.rs` now declares only `pub mod common; pub mod routes; pub mod services;`.
- All internal `crate::X` and public `ovalbot::X` paths rewritten (`main.rs`, `bin/create_admin.rs`, `tests/*`). Clean break — no compatibility `pub use`.
- No change to `Cargo.toml`, Docker, CI or migrations (`Dockerfile` copies `src ./src` wholesale).
- Verified : `cargo test --workspace` green, clippy `-D warnings` + `fmt --check` green.

### 2026-10-14 — Coverage: routes + mailer transport
- Goal: raise coverage on `src/services/auth.rs`, `src/services/mailer.rs` and the whole `src/routes/` layer.
- `ResendMailer` gained an injectable `base_url` (`with_base_url`), default `https://api.resend.com`.
- `tests/routes.rs` (29 tests): full HTTP layer via `ovalbot::app(state)` + `tower::ServiceExt::oneshot` — register/login/logout/me, admin (list/activate/delete), calendar (teams/matches), notifications (subscribe/settings), telegram (link/unlink/webhook). Covers `AuthUser`/`AdminUser`/`ActiveUser` + `load_session`/`load_user` (missing/expired/unknown session, deleted user).
- `tests/mailer.rs`: transport tests against a tiny in-process **axum** mock (binds `127.0.0.1:0`, captures the last request) — `send_welcome`/`send_match_alert` POST `/emails` (auth header + JSON body), non-2xx → `MailError::Api`. No new dependency. `src/services/mailer.rs` unit: `NoopMailer` + default `base_url`.
- Note: `wiremock` was tried first but its heavy dep tree made the `mailer` test binary OOM the linker on the memory-constrained arm64 dev box → replaced by the axum mock.
- `tests/common/mod.rs`: shared `test_state`/`test_state_with`, `insert_user`, `insert_session`, `insert_user_with_password`.
- Note: sqlx enables SQLite foreign keys by default in `#[sqlx::test]`; the orphaned-session test toggles `PRAGMA foreign_keys = OFF` on a dedicated connection.
- Not covered: `mailer::from_env` (env vars, parallel-test race) — left out.
- Verified : `cargo test --workspace` green, clippy `-D warnings` + `fmt --check` green.

### 2026-10-14 — "Bot settings" modal (UI only)
- `frontend/src/routes/+page.svelte` : a robot button (inline SVG) added next to the bell on **every** match card, opening a native `<dialog>` "Bot settings".
- Modal content: checkboxes "Search for duo tickets" / "Search for single tickets" + number input "Search group tickets". Local `$state` only.
- **No backend/API/persistence, nothing triggered** — `Save` just closes (placeholder for Phase 4).
- Unrelated to the admin card's "Bot settings" link (left unchanged).
- Verified : `npm run check` (0 warning) + `npm run build` green.

### 2026-10-17 — Ticket request modal (frontend) + transmission to the backend
- Goal: let each user describe the tickets they want per match (one option per match), and transmit the parameters to the backend — bot integration and persistence come later.
- Frontend: `BotSettingsModal.svelte` → `git mv` `TicketRequestModal.svelte`, rewritten. Exclusive modes (radio): **Single** (1–10, max price per ticket, bought as they become available), **Duo** (one pair, max price for the pair), **Group** (2–10 places, **pelouse only**, no price — the pelouse rate is automatic). Inactive fields stay `disabled` but keep their values. Prices stored in **cents**, validation mirrored in the UI (`Save` disabled + inline reason), `Remove request` only when a draft exists.
- `frontend/src/lib/types.ts`: `TicketKind`, `TicketRequestDraft` (UI draft, three sub-objects) + `TicketRequestInput` (wire union, tagged on `kind`).
- `frontend/src/lib/api.ts`: `putRequest(draft)` (`PUT /api/requests/{match_id}`), mapping draft → wire union lives here.
- `+page.svelte`: `requests` keyed by match id, robot button turns active when a request exists, `saveRequest` is async — the modal stays open and shows the error if the server refuses.
- Backend: `src/routes/tickets.rs` — `PUT /api/requests/{match_id}` (`ActiveUser`), payload = tagged enum `TicketRequestInput`, bounds validated (mirror of the modal, `MAX_PRICE_CENTS = 100_000`), then `tracing::info!` and `204`. New `AppError::InvalidTicketRequest` → `400 invalid_ticket_request`. `AppState` unchanged.
- **No persistence, no `GET`/`DELETE`, no decision logic, no bot** — the frontend stays the source of truth for the UI (drafts are lost on reload, assumed).
- Tests: 4 unit (`is_valid` per kind) + 3 route tests (`tests/routes.rs`: every kind → 204, out-of-range → 400, anonymous → 401 / waiting → 403). Smoke-tested end to end (`RUST_LOG=ovalbot=info` shows `ticket request received` with `user_id`/`match_id`/params).
- Verified: `cargo test --workspace` green, clippy `-D warnings` + `fmt --check` green, `npm run check` (0 warning) + `npm run build` green.

### 2026-10-17 — Ticket request removal (transmission + log)
- Goal: transmit the removal of a request to the backend, still without persistence.
- Backend: `DELETE /api/requests/{match_id}` in `src/routes/tickets.rs` (`ActiveUser`, no `State`), logs `ticket request removed` with `user_id`/`match_id`, returns `204` — idempotent (a missing request is not an error). Route merged with `PUT` on the same path in `src/lib.rs`.
- Frontend: `deleteRequest(matchId)` in `api.ts`; `+page.svelte`'s `removeRequest` is now async and updates the local map **only after** the server acknowledges (no optimistic removal); `TicketRequestModal.svelte` gains a `removing` state (`Removing…`, buttons disabled) and `saveError` → `serverError`, kept open on failure.
- Tests: 2 route tests (`tests/routes.rs`: anonymous → 401 / waiting → 403, and two consecutive deletes → 204).
- Verified: `cargo test --workspace` green (34 route tests), clippy `-D warnings` + `fmt --check` green, `npm run check` (0 warning) + `npm run build` green; smoke test shows `ticket request removed user_id=1 match_id=42` and `401` when anonymous.

### 2026-10-18 — Ticket request persistence (SQLite, no cache)
- Decision: the database is the single source of truth; the in-memory `TicketManager` (RwLock HashMap) is **removed**. Rationale: the final "accept this offer" decision must be an atomic conditional `UPDATE` in SQL (a cache cannot validate), and SQLite (embedded, indexed, µs queries) makes a mirror unnecessary. Cache can be added later behind the same service API if profiling justifies it.
- Migration `0009_create_ticket_requests.sql`: `(user_id, match_id)` PK with `ON DELETE CASCADE`, flat columns `kind`/`quantity`/`max_price_cents`/`places`, `status TEXT DEFAULT 'pending'` (`pending|accepted|purchased|failed|expired|cancelled` always included — SQLite requires a table rebuild to change a CHECK), `created_at`/`updated_at`, 3 `CHECK`s (note: SQLite passes a CHECK that evaluates to NULL, hence explicit `IS NOT NULL`), indexes on `match_id` and `status`.
- `src/services/tickets.rs`: `TicketKind`/`TicketStatus` (`sqlx::Type`, `rename_all = "lowercase"`), `TicketRequestView` (`FromRow` + `Serialize`, flat shape), `RemoveOutcome { Removed, NotFound, Locked }`, `TicketRequestInput::columns()`.
- Service: `upsert(pool, user_id, match_id, &input)` (atomic `INSERT .. ON CONFLICT(user_id, match_id) DO UPDATE .. WHERE status='pending' RETURNING ..` — one round trip, no duplicate accounts, `created_at` preserved, `None` row → `409`), `remove(pool, ..)` (`DELETE .. WHERE status='pending' RETURNING ..` then a `SELECT` to distinguish `NotFound` from `Locked`), `list_for_user(pool, ..)`. The old `put_request`/`delete_request` wrappers are gone; routes call the service directly.
- HTTP: `PUT`/`DELETE /api/requests/{match_id}` keep their `204` contract (DELETE stays idempotent, now `409 ticket_request_locked` when the row left `pending`); new `GET /api/requests` returns the current user's requests ordered by match id. `AppState` lost its `tickets` field (main + tests reverted).
- Logs: `ticket request created` / `ticket request updated` (distinguished by comparing the returned `created_at` to the bound `now`), `ticket request removed` only when a row was actually deleted.
- Tests: 9 service integration tests (new `tests/tickets.rs`: insert/update-in-place with `created_at` preservation, per-user isolation, kind switch nulls out outgoing columns, locked upsert/remove, scoped sorted list, user-delete cascade, CHECK violation rejection) + 7 new route tests (persistence, second PUT updates in place, survives a new `app()` over the same pool, delete removes from list, list scoped/auth-guarded, locked → `409`).
- Verified: `cargo test --workspace` green (28 lib unit incl. `columns_maps_each_kind`, 9 tickets, 41 routes), `cargo fmt --check` + `clippy --all-targets -D warnings` green, `npm run check` (0 warning). Note: full `cargo test` OOM-killed the linker once on this arm64 box; rerun with `--jobs 2` is enough.
- Remaining (later): frontend sync via `GET /api/requests` (load + prefill modal), bot Phase 4 (`candidates(match_id)` + atomic `claim()`), optional match snapshot columns.

### 2026-10-18 — TELESCRAP bot import + integration étape 1 (scan → logs)
- Goal: integrate the imported TELESCRAP repo (`bot/`) as OvalBot crates, validate the scan pipeline operationally by logging found seats in the terminal. **No ticket_requests linkage yet** (no matching, no notifications, no migration).
- Decisions: (1) no git history — imported in one commit (`bot/.git` dropped); (2) keep curl + openssl transport (no reqwest port); (3) `filter` crate dropped — OvalBot will decide via SQL matching against `ticket_requests`; (4) SR only (`ClubType::Ubb` removed); (5) removed redb persistence + resale-link cache — scan is stateless (the match list page carries resale links; enrichment/cache can return later if needed); (6) aggressive mode (login / add-to-cart / form tokens / Session cookie jar) removed entirely — Phase 4B will re-implement from scratch; `SeatAction` → `SeatId { pack_id, ticket_id }`, `PageContext` reduced to `category_names`, `FetchHtml` reduced to `get_html`.
- Structure: `bot/parser` + `bot/scanner` moved up from `bot/crates/*`, single crate dirs (no more workspace-in-bot); root `members = ["calendar", "bot/parser", "bot/scanner"]`.
- `parser` (curl GET + proxy pool, scraper, chrono): `match_manager::get_seats_from_matches(club, nature)` = one blocking call → match-list parse → seat pages; `html_extract::FetchHtml` (get_html only); `proxy` module kept (`PROXY_ENABLED` default flipped to **false** — direct connections unless `PROXY_ENABLED=true`); preview parser kept but unused.
- `scanner` = thin async wrapper: `app::scan::run_scan(club, nature) -> Vec<Encounter>` (`spawn_blocking`, no config struct / diff / notifier / app_state / scan loop).
- OvalBot integration: `spawn_bot_scan_loop()` in `main.rs` — `BOT_ENABLED` (default `false`), `BOT_SCAN_INTERVAL_SECS` (default 300), logs per scan: info summary `bot scan: N encounter(s), M with resale seats` + debug lines per encounter/seat (title, date, category, full_name, price, pack_id, ticket_id). `tracing-subscriber` gained the `tracing-log` feature (parser's `log::` messages appear in the terminal).
- Diff added (same day): scans are now deduplicated — `SeatKey { title, date, pack_id, ticket_id }` (encounter keyed by title+date only, `Encounter.id` is volatile; seats keyed by site-native ids), `collect_seat_keys` + `log_scanned_encounters(encounters, previous) -> current` in `main.rs`. Info summary every scan (`bot scan: N encounter(s), M seat(s) on resale, K new since last scan`), per-seat debug lines only for seats absent from the previous scan (`bot scan: new seat on resale`); loop keeps the previous set in memory (reset on restart → first scan logs everything once). In-memory only — durable dedup arrives with the `ticket_offers` table at étape 2. 4 bin unit tests (stability, added seat, removed-then-back seat, no-seats).
- Local secrets kept on disk, never committed: `.gitignore` adds `/bot/.env`, `/bot/parser/.env` (real shop credentials, reused in Phase 4B), `/bot/.private/`, `/bot/config_scan.json`, `/bot/proxies.txt` (`matchs.db` already covered by `*.db`); deleted `bot/parser/temp/` (postman dumps), stray `.DS_Store`, crate READMEs + nested Cargo.locks.
- Docker: builder stage gained `libcurl4-openssl-dev libssl-dev` + `COPY bot ./bot`; runtime image gained `libcurl4 libssl3`. Devcontainer installs `libcurl4-openssl-dev` and its dependency prefetch (`cargo fetch` step) now `COPY bot ./bot` too — without it, `cargo fetch` failed on CI with "failed to load manifest for workspace member `/tmp/prefetch/bot/parser`" since the root workspace now lists the bot crates.
- Smoke test (real scan, no login): `BOT_ENABLED=true RUST_LOG=ovalbot=debug,parser=info` → `bot scan: 5 encounter(s), 0 with resale seats` (UBB 25/10, Aviron Bayonnais 8/11, USAP 28-29/11, Castres 19-20/12, Pau 02-03/01); proxy-off INFO log bridged correctly. Seat-level parsing not yet exercised against a real open resale (none live today) — first open resale should be watched in logs.
- Verified: `cargo test --workspace` green (parser 29 inline tests kept), `cargo fmt --check` + `cargo clippy --all-targets -D warnings` green (imported code linted up to OvalBot's gate incl. let-chains refactors), smoke OK.
- Remaining (étape 2): map `Encounter` → OvalBot `match_id` (title opponent + date ±12h vs calendar snapshot), `ticket_offers` migration, `proposals::ingest`, per-user matching vs `ticket_requests` → mailer/Telegram notification. Later: Phase 4B cart flow from scratch, UBB support, optional in-memory resale-link cache, CI deploy image rebuild with curl deps.

### 2026-10-18 — Frontend reload of ticket requests

- Goal: after a reload, the user still sees the matches they sent ticket requests for (robot button active, modal prefilled, removal possible).
- `types.ts`: `TicketRequestStatus` (6 unions) + `TicketRequestView` (wire shape of `GET /api/requests`, snake_case like `UserView`/`MatchView`).
- `api.ts`: `listRequests()` + `toTicketRequestDraft(view)` (inverse of `toTicketRequestDraft`'s input mapping; inactive sub-objects stay null/default, the modal already tolerates that).
- `+page.svelte`: `statuses` map keyed by match id; `onMount` loads teams/notifications/requests with `Promise.all` (`listRequests().catch(() => [])` so an expired session doesn't block the page); `saveRequest`/`removeRequest` keep `statuses` in sync; the robot `open()` call passes `statuses[match.id]`.
- `TicketRequestModal.svelte`: `open(selected, draft, existingStatus?)` + `locked` derived from `status !== 'pending'`. When locked (accepted/purchased/…): inline alert “This request is now “ACCEPTED” and can no longer be modified.”, whole `<fieldset disabled>` (radios + inputs) and both `Save`/`Remove` buttons disabled — avoids a bare 409.
- Cleanup: removed a duplicate `let calendar = Arc::new(...)` in `main.rs` (shadowing leftover from the `TicketManager` removal).
- Smoke test (real server): login as admin → `PUT /api/requests/42` → `GET /api/requests` returns the exact wire shape (`match_id`, `kind`, `quantity`, `max_price_cents`, `places`, `status`, timestamps); log shows `ticket request created user_id=1 match_id=42`; bundle checked (`api/requests` present in the built JS).
- Verified: `npm run check` (0 warning) + `npm run build` green, `cargo fmt --check` + `clippy --all-targets -D warnings` green.
- Remaining (later): cross-team “my requests” summary, bot Phase 4.

### 2026-10-18 — Bot coverage push + preview removal
- Goal: raise `bot/` test coverage (parser was ~40% module-wide with key files at 0%), then drop the Pacifa3d seat-preview retrieval entirely (OvalBot will never use the visual preview).
- Fixtures committed under `bot/parser/src/app/clubs/larochelle/fixtures/`, captured live on 2026-10-18: `match_list.html` (97 KB billetterie home: 31 cards, 5 rugby) and `seat_page.html` (70 KB real open basketball resale page — ÉVREUX product 1368, 3 packs with real seat JSONs; rugby resale for UBB existed too but with no listable seats). Frozen values asserted in tests.
- New tests (parser 28 → 54): `parse_match` (fixture assertions: counts, rugby titles/dates, resale links absolutised, badge-over-title priority, no-href resale `<button>` ignored, dedup, titleless cards skipped), `parse_seat` (fixture: pack/ticket ids, price from `amount_by_ticket`, category via `drupal-settings-json` attributes, composition parsing; malformed `data-json` skipped; unknown category id → empty name; `get_seat_composition` unit), `match_manager` (fake `FetchHtml`: nature filtering, fetch-error → empty/seats-untouched, resale seats populated, no-link → empty seats), `web.rs` (std `TcpListener` canned-HTTP mock: body round-trip, connection refused; `set_proxy_mode`), `club.rs`/`club_manager.rs` trivial, `parse_seat_preview` pure parts (`translate_access`/`resolve_row_id` extracted) — preview parts removed after (see below). `src/main.rs`: `env_flag`/`env_u64` tests (unique `OVB_TEST_*` names).
- Gotchas baked into tests: `<script>` text is a raw element — HTML entities inside `drupal-settings-json` are NOT decoded (synthetic scripts must use real quotes); `MatchNature::from_title` requires the exact prefix "stade rochelais"; PACIFA3D row-id prefixing applies only to 3-letter MACIF groups (FKJ/BRP/DMN), not 2-letter ones (AS, GH…).
- Preview removal (user decision): deleted `parse_seat_preview.rs`, `ParseSeatPreview` trait, `get_seat_preview` (no remaining callers since the aggressive-mode import), `SeatInfo.preview_url` field (+ its 2 `None` construction sites). `SeatComposition` kept (used by seat logs).
- Coverage: TOTAL 71.71% → 84.80% (`parse_match` 100%, `parse_seat` 99.2%, `web.rs` 92.2%, `match_manager` 88.2%, `club.rs`/`club_manager` 100%). Left uncovered by design: network/env paths (`proxy_api` env-driven fetch, `proxy_core` API fetch, `scan.rs` wrapper, `create_admin`, `from_env` fns).
- Verified: `cargo test --workspace --jobs 2` green (17 suites), `cargo fmt --check` + `cargo clippy --workspace --all-targets -D warnings` green, no `preview` reference left in the workspace.

### 2026-10-18 — Encounter → match_id resolver (bot ↔ calendar bridge)
- Goal: tie scanned billetterie encounters to the OvalBot calendar `match_id` (stable LNR id shared with `ticket_requests`/match notifications). Identification only — no persistence, no notification (étape 2 next).
- Key insight: a **year-less `(month, day)` window** comparison suffices — each month occurs once per LNR season, so no year inference anywhere. Windows replace the earlier "±12h" idea (billetterie dates are often weekend ranges: "week-end du 28/29 novembre").
- `calendar/src/match_date.rs` gains `DateWindow { from, to }` (inclusive `(month, day)` pairs, `overlaps()`) and a free `parse_window(date)` that tolerates BOTH sides' formats with one generic token-scanner: LNR kickoffs ("samedi 10 octobre 14h30", "samedi 28 novembre – dimanche 29 novembre"), billetterie dates ("dimanche 25 octobre à 21h05" — times never parse as days), slash pairs ("week-end du 28/29 novembre"/"02/03 janvier"). Exported via `calendar::`.
- New `src/services/matching.rs`: `resolve(encounter, events) -> Result<u32, ResolveError>` — rules in order: `nature == Rugby` (guards the confirmed trap "BORDEAUX🍴REPAS D'AVANT-MATCH", same window as UBB and aliasing to it), `TeamType::from_name(title)` (reused as-is, covers all 5 fixture rugby titles; European cup opponents are outside the LNR calendar → `UnknownOpponent`, logged and dropped), date window from `Encounter.date`, then home (`team == StadeRochelais`) + `opponent` + `status != Finished` + kickoff-window overlap; **exactly one** candidate → `Ok(id)`, 0 → `NoCalendarMatch`, 2+ → `Ambiguous` (never a guess). `ResolveError` variants + Display for logs.
- Wiring: `CalendarService::snapshot()` (full `Vec<Event>` clone of the RwLock); `spawn_bot_scan_loop(calendar)` now takes the calendar Arc (`main()` uses `state.calendar.clone()`); per scan it snapshots and `log_resolved_encounters` logs `bot scan: encounter mapped {title, date, match_id}` at info, `encounter not resolved {title, date, error}` at debug for unknown/unmatched. The existing seat-diff log fn is untouched.
- Note: live accuracy — `run_scan` filters by `MatchNature::Rugby`, so REPAS/PARKING/BASKET cards never reach the resolver anyway (the `NotRugby` guard protects direct callers); cards with a future-opening "MISE EN VENTE" badge are parsed as `Other` and thus excluded from the scan until their resale opens (cup games like Connacht would only appear if their badge turns to RUGBY).
- Tests: 6 `parse_window`/overlap cases (`calendar` crate → 34 lib tests) + 6 `resolve` tests (each of the 5 fixture rugby titles vs hand-written LNR events incl. Tbd kickoffs and range kickoffs; the repas card with a matching title-alias and window still rejected via nature guard; Connacht → unknown opponent; empty date; away/other-opponent/finished/mismatched-window; same-opponent double overlap → Ambiguous). `scanner` untouched, no new deps, no migrations.
- Smoke (real, 2026-10-18): all 5 rugby encounters mapped to real LNR ids — UBB **11864** (25/10, `Scheduled`), Bayonne **11877** (8/11), USAP **11885** (28-29/11, `Tbd` vs weekend-range window: Tbd matches resolve too), Castres **11899** (19-20/12, `Tbd`), Pau **11913** (02-03/01, `Tbd`) — mapping visible ~2s after scan start. Bonus: the UBB resale actually had 1 live seat (Catégorie 3, MACIF BRP Nord, Rang Y · Siège 10, 49.00 €, pack 33727/ticket 49255) — seat parsing exercised against a real open resale end-to-end for the first time.
- Verified: `cargo test --workspace --jobs 2` green (17 suites), `cargo fmt --check` + `cargo clippy --workspace --all-targets -D warnings` green.
- Remaining (étape 2 next): persist resolved offers in `ticket_offers` (match_id included at ingest), then users matching vs `ticket_requests` (kind/quantity/price) and mail/Telegram notifications.

### 2026-10-18 — Scan logging merged, event_id in seat logs
- `log_resolved_encounters` and `log_scanned_encounters` merged into a single `log_scanned_encounters(encounters, events, previous)` — resolution runs once per encounter (was twice, split across the two fns). Per encounter: `Ok` → info `bot scan: encounter mapped {title, date, match_id}`, `Err` → debug `bot scan: encounter not resolved {…, error}` (was emptied to `_ => ()` by mistake mid-edit, which silently dropped mapped lines).
- Per-seat debug lines (only for new seats, unchanged trigger) now carry `event_id = ?Option<u32>` — `Some(LNR id)` when the encounter mapped, `None` otherwise (e.g. cup resales outside the calendar). Replaces the author's in-progress `math_id = %event.id.` line (invalid: slice `.id` + `%Event` has no `Display`).
- Tests: the 3 diff-suite call sites updated to the new 3-arg signature (empty `&[]` snapshot — seat-key collection is orthogonal to the calendar); new guard test `events_do_not_change_the_collected_keys` — a Bayonne encounter scanned with a matching calendar `Event` (11877, range kickoff) collects the exact same keys as with no events, proving resolution only feeds logs. Bin suite now 5 tests.
- Live logging redirects: `/home/devuser/…/shell/*.out` stream files or a foreground run instead of `nohup` (0-byte redirect observed this time); server relaunched (PID 174080), `/api/version` OK.
- Verified: `cargo test --workspace --jobs 2` green (17 suites), `cargo fmt --check` + `cargo clippy --workspace --all-targets -D warnings` green, foreground smoke shows both `encounter mapped` lines and the summary on the live billetterie data.

### 2026-10-20 — Demandes ↔ seats-alert bridge (durable) + email/Telegram delivery
- Two user-validated stages shipped together: (1) a logs-only verification of the match_id ↔ user_id link, then (2) conversion to real notifications — trigger = resale seats that are **new**, channel gates = the existing `notify_email`/`notify_telegram` flags, durable anti-spam = the `ticket_offers` table (the in-memory `SeatKey` diff now only feeds the terminal logs).
- Stage (1) delivered `tickets::pending_requesters` (pending requesters of one match) wired as scan-loop log lines, then got replaced by stage (2). Fix along the way: the working tree carried pre-existing uncommitted edits (the `env_u64` test rewritten to `assert_eq!(…, 7)` vs HEAD's `60`, plus a 2-line comment in `matching.rs`) — test restored in line with the code's `trim()` (`" 60 "` parses to 60); the comment kept.
- Stage (2) (the real notifications):
  - Migration `0010_create_ticket_offers.sql`: `(match_id, title, date, pack_id, ticket_id, first_seen_at)`, PK `(match_id, pack_id, ticket_id)` + match index. Deliberately minimal: the notification-dedup key; Phase 4 may extend it.
  - `tickets::record_offers(pool, match_id, title, date, &[Seat]) -> Vec<OfferKey>`: per-seat `INSERT ... ON CONFLICT DO NOTHING RETURNING` — returns only the seats it actually inserted. A seat already recorded (including from a previous process lifetime) never fires again. `PendingRequester` widened at the same time (JOIN users: `email`, `telegram_id`, `notify_email`, `notify_telegram`).
  - Mailer: new `SeatAlert {opponent, date, seats: Vec<SeatBrief {category, price}>}` + shared `seats_listing()` (email/Telegram); trait method `send_seats_alert` (+ Resend, Noop, `FailingMailer`/`RecordingMailer`); `seats_alert.html` template (subject `Seats on resale: Stade Rochelais vs {opponent}`); `EmailTemplates`/`load_templates` now hold 3 templates with built-in fallbacks.
  - `notifications::notify_new_seats(state, match_id, &SeatAlert)`: fan-out mirroring `process_one` (recipients via `pending_requesters`, per-channel gating, best-effort `warn` + continue, single info line with `emailed`/`messaged` counts, short Telegram text with the listing). Sends nothing when nobody holds a pending request for the match.
  - `bot.rs`: `log_pending_requesters` removed → `notify_fresh_offers(state, encounters, resolutions)`: resolved encounter + seats → `record_offers` → (non-empty return) → `SeatAlert` of just the fresh seats → `notify_new_seats`. `new_seat_keys` removed too (the table is now the trigger; the previous `SeatKey` diff serves the terminal logs only). `spawn(AppState)` keeps the whole `state` inside the task (pool + mailer + telegram reachable).
- Tests: `record_offers` (first call fresh, identical re-scan empty, dedup key per match, no-seats no-op), `pending_requesters` with contact/flags (3 widened tests), `notify_new_seats` (per-channel via `RecordingMailer`/`RecordingTelegram`: linked vs unlinked, preferences, no requesters → nothing), `send_seats_alert` transport + body (axum mock). Counts: lib 42 (−1: the `new_seat_keys` test left with its function), tickets 15, notifications 11, mailer 6.
- Smoke (live): `create_admin` on `/tmp/ovalbot-smoke.db`, server `RUST_LOG=ovalbot=info,ovalbot::services::bot=debug BOT_ENABLED=true`, login + 5× `PUT /api/requests/{11864,11877,11885,11899,11913}` (all 204, `GET /api/requests` lists them) → two scans `5 encounter(s), 0 seat(s), 0 new`, zero warns, zero `encounter not resolved` lines. The alert trigger could not be demonstrated against real data: **no seats on resale today** (the UBB resale that had 1 live seat on 10-18 no longer lists any). Watch `ticket offers recorded` / `seats alert processed` on the first open resale.
- Gotchas: `RecordingMailer` (tests/common) must implement every `Mailer` trait method or the route integrations stop compiling; per-user assert ordering `[email-only, telegram-only]` comes from `ORDER BY user_id`, not from the channels.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites).
- Remaining (next stage): per-kind eligibility matcher (Single/Duo/Group + price-in-cents parsing + pelouse category) slotted between `record_offers` and `notify_new_seats`; richer email body (billetterie link); real end-to-end Telegram check (only Noop today).

### 2026-10-24 — Seats-alert email responsive on mobile (Proton fix)
- Goal: reported truncation/bad line-wrapping around the price on mobile (Proton Mail). Diagnosis: the seats row is a 2-cell auto-layout table with **no column hints** (narrow clients recompute columns → price clipped or split "49.00"/"€"), compounded by stacked paddings (~232px of seats-table width on 360px, ~192px on 320px). Approach kept fluid (100% + `max-width`) — no `<style>`/media queries/viewport-meta reliance (stripped by Proton and most mobile clients anyway).
- `alerts.rs` `seat_html_row`: price cell now `width="1%"` (HTML attribute + inline) + `white-space:nowrap` + `padding-left:12px` — a table-column hint no client can strip: the price column shrinks to its nowrap minimum and the label column folds at word boundaries; label cell `width="99%"` + `line-height:1.4`; both label/price rows gain `padding-top:8px` (consecutive seats were previously glued together).
- `templates/seats_alert.html`: outer padding `40px 16px` → `24px 12px`, content `36px 32px` → `28px 20px`, footer `32px` → `24px` (≈32px of seats width reclaimed on mobile, near-invisible on desktop within the 560px card); `bgcolor` fallbacks added on the card/banner (#FFD500)/date/seats/footer `<td>`s (Outlook desktop ignores CSS `background-color`/`linear-gradient` → previously transparent). Colors, copy, CTA unchanged.
- `mailer.rs` `DEFAULT_SEATS_ALERT_HTML`: `{{seats_html}}` was injected **outside** any `<table>` (orphan `<tr>` rows re-parented by client parsers) → now wrapped in a proper `width="100%"` presentation table. Transport tests use this fallback and still pass (content assertions unaffected).
- Tests: `seats_html` unit test asserts the responsive markers (`width="1%"` present, `width="99%"` ×2, `white-space:nowrap`); no behavior change elsewhere.
- Preview: rendered via a throwaway `examples/render_seats_preview.rs` (deleted after use) → `/tmp/seats_alert_preview.html` with fixture seats (long bloc, pelouse, no-position) for a mobile sign-off in Proton.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites).

### 2026-10-22 — Durable resale links (`resale_links`) + direct poll, `SeatKey` diff retired
- Goal: persist the bot's billetterie links so the home page is only hit for **discovery** and the open-resale product pages are polled **directly** each tick — plus one single "new seats" source of truth (`ticket_offers`), killing the in-memory `SeatKey` diff (the old `previous` HashSet reset on restart and re-logged stale seats as "new").
- Live facts driving the design (2026-10-21/22): the Wetix waiting queue (`307` → `static-staderochelais.mutu.fa.wetix-agency.fr`) is intermittent and hits home **and** product pages; a stored resale link stays pollable even when the home card stops advertising it (UBB `1357` still `200` with "Aucun" after its resale closed); the home page is the only place resale links ever appear (`/fr/cse-rugby` is login-gated, `/fr/billetterie-secondaire` is not a listing, main product pages do not link to their resale product).
- Migration `0011_create_resale_links.sql`: `(title, date)` PK (stable site keys, cf. the old TELESCRAP `stable_id`), `resale_link`, nullable `match_id`, `first_seen_at` (preserved) / `last_seen_at` / `last_scanned_at` / `last_scan_status` (`ok|no_seats|queue|http_error` — no CHECK, deliberate), index on `match_id`.
- New `src/services/resale.rs`: `ScanTarget::to_encounter` (rebuilds a parser `Encounter` for the seat fetch + `date_passed()`), `upsert_discovered` (one `INSERT .. ON CONFLICT UPDATE RETURNING (first_seen_at = ?)` per link, distinguishes insert/update; `excluded` is NOT usable in SQLite `RETURNING`), `links_to_scan` (deterministic order), `mark_scanned`, `delete_one`; `DiscoveryCounts` (`with_link/inserted/updated`) feeds the log line. Links-only by contract: encounters without a link are never stored; rows absent from a discovery pass are left untouched (a link learned earlier keeps polling).
- Parser split: `controller::html_extract` gains `Fetched` + `FetchHtml::get_html_tracked` (default impl = plain body, the real `WebClient` returns curl's `effective_url`); `match_manager` gains `ScanError {Fetch, WaitingQueue}` + `is_waiting_queue` (host `wetix-agency.fr` or the bare "Move to waiting queue" body), `get_home_encounters` (discovery, no seat fetch — the old `content.unwrap_or_default()` silent failure became a real error), `get_seats_for_encounter` (direct poll, injectable `get_seats_with` for tests); `get_seats_from_matches`/`scanner::run_scan` deleted → `scanner::{discover, fetch_seats}`.
- `services/bot.rs` rewritten as two passes: `discover_home` (paced by `BOT_HOME_REFRESH_SECS`, default 60; first tick always; queued/failed home → warn, never aborts; 0 parsed cards warns and forces a retry next tick) then `poll_links` (every `BOT_SCAN_INTERVAL_SECS`, default 60): per target → `date_passed()` → `delete_one` + log, else fetch seats → `record_offers` → per-fresh-seat info lines + poll summary → `notify_new_seats` → `mark_scanned`. Unresolved links (basket!) are polled but never recorded/alerted (debug log).
- `SeatKey`/`collect_seat_keys`/`log_scanned_encounters`/`previous` gone: logged seats == `record_offers`-inserted seats, shared with the alert via `seats_matching` (unit-tested). Restart no longer produces the false "new seat" storm (verified live: second start logs `new=0 updated=2`).
- Tests: 7 `tests/resale.rs` integration (insert/update-in-place with timestamp preservation, link replacement on a new wave, match-id refresh, deterministic order incl. `match_id IS NULL`, `mark_scanned`, retirement by past date), parser `is_waiting_queue`/queue via Stub (`get_seats_with`), `WebClient::get_html_tracked` effective URL. Gotcha: error enums can't `assert_eq!` against `Result<Vec<Encounter>, _>` (no `PartialEq` on `Encounter`) → `matches!`/panic patterns; closed-port network tests race with other tests' ephemeral listeners → stub-based tests preferred.
- Smoke (live, two runs): `bot home refresh cards=31 links=2 new=2 updated=0` (ÉVREUX j6 23/10 + DENAIN j8 06/11, both basketball) then `new=0 updated=2` on restart; poll marks `no_seats` (closed product) / `ok`; unresolved encounters drop to debug. README gains the `resale_links` probe queries + the `BOT_HOME_REFRESH_SECS` row; `BOT_SCAN_INTERVAL_SECS` default aligned to 60 everywhere (README/compose kept `300` before — the 2026-10-19 mismatch is reconciled). Side fix in `notify_new_seats`: the `emailed`/`messaged` counters were declared but never incremented (clippy `unused_mut` would have failed the gate).
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites, 61 parser + 7 resale).
- Remaining: per-kind eligibility matcher between `record_offers` and `notify_new_seats`; dead-link (non-product page) detection beyond the queue; per-kind observability for basket links if they become interesting.

### 2026-10-22 — Alert payloads extracted out of the mailer (`services::alerts`)

- Motivation: `MatchAlert`/`SeatAlert`/`SeatBrief` + the shared `seats_listing()` formatting lived inside the **email transport** (`mailer.rs`) while being consumed by both channels — `notifications.rs` (Telegram text) and `bot.rs` (alert building) imported alert data types from a transport. Now that Telegram consumes the same listing, the coupling had to go.
- New `src/services/alerts.rs`: channel-neutral payloads (`MatchAlert`, `SeatBrief`, `SeatAlert`) + `seats_listing()` — pure data + display, no transport, no persistence. `mailer.rs` keeps only the `Mailer` trait, Resend/Noop and the templates, and imports the types from `alerts`; no `pub use` compatibility shim (same "clean break" policy as the 2026-10-14 layering).
- Route/behavior contracts untouched: `Mailer` trait signatures, `notify_new_seats`, `bot::poll_one` unchanged — a pure move plus fixture hygiene.
- Fixture fixes riding along: `tests/mailer.rs` still asserted the pre-`bloc/row/seat_number` listing format ("Pelouse · 49.00 €") → updated to the current one ("NORD - MACIF BRP - Rang U - 2 for 49.00 €"); `tests/notifications.rs` fixtures carried prices already suffixed with `€` ("45.00 €") while `seats_listing` appends `€` itself (parser raw prices are unsuffixed, e.g. "44.00" per `match_manager` tests) → fixtures normalized to raw prices, format aligned to its own doc ("for {} €" with a space). The notifications assertion `contains("45.00 €")` keeps passing via the listing output.
- Gotcha: `#[cfg(test)]` in `mailer.rs` uses `use super::*` — `SeatAlert` came through but `SeatBrief` needed its own import; `seat_number` is `u64` (Copy) → clippy caught a needless `.clone()` in `bot.rs`.
- Updated files: `src/services/{mod,mailer,notifications,bot}.rs`, new `src/services/alerts.rs`, `tests/{mailer,notifications}.rs`, `tests/common/mod.rs` (`RecordingMailer` imports).
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites, 61 parser + 6 mailer + 41 routes + 7 resale).

### 2026-10-22 — Seats-alert email redesigned (new template, real resale-link CTA, French copy)
- Goal: replace the plain `seats_alert.html` with the user-provided "Match Day" design (dark slate + yellow `#FFD500` gradient banner, "Alerte Revente" pill, CTA button) — validated choices: one styled row per seat (no per-category aggregation), the CTA points at the real billetterie resale link, and subject/plain-text/Telegram copy all switch to French (body rows follow the site's own field naming).
- `templates/seats_alert.html` fully replaced: `{{opponent}}` (Affiche box), `{{date}}` (📅 box), `{{seats_html}}` (inside the seats card — one generated `<tr>` pair per seat), `{{link}}` (CTA `href`). Footer reworded ("Envoyé par OvalBot…") to avoid a hard-coded year.
- `alerts.rs`: `SeatAlert` gains `link: String` (the `resale_links.resale_link` value; empty when unknown) + `seats_html()` → `seat_html_row(per seat)` rendering `🎟️ {bloc} | {price} €` bold row + gray `Rang {row} · Siège {n}` detail row; empty parts dropped (pelouse has no bloc → generic "Place" label, packs with no position lose the detail row). 2 unit tests (row pairs + missing-parts tolerance).
- `mailer.rs`: subjects/text French (`Nouvelles places en revente : Stade Rochelais vs {opponent}`), render vars `opponent`/`date`/`seats_html`/`link` (empty link → `#` fallback, tested); `DEFAULT_SEATS_ALERT_HTML` (fallback) rewritten in French around `{{seats_html}}`/`{{link}}`; doc comments updated.
- `notifications.rs`: Telegram seats message now French ("Places de rugby en revente : … / Nouvelles places (N) : …") and appends `Réserver : {link}` when non-empty — test assertions (`Aviron Bayonnais`, `45.00 €`) unaffected.
- `bot.rs`: `link: target.resale_link.clone()` at the `SeatAlert` construction — the link was already persisted, it just never reached the channels before.
- Fix riding along: `seats_listing` format string said `for {}€` while its own doc (and the 2026-10-22 extraction journal) claimed `for {} €` — the space was never actually applied; now aligned.
- Tests: `tests/mailer.rs` transport test rewritten (French subject, listing + link in plain text, styled rows + `href` in the HTML) + new `send_seats_alert_falls_back_to_hash_without_link`; fixtures normalized to parser-style raw values (`row: "U"`), `SeatAlert` literals gain `link` (notifications fixture, mailer unit test). Preview of the rendered email generated at `/tmp/seats_alert_preview.html` for user sign-off.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites, 41 lib + 7 mailer + 41 routes + 61 parser).

### 2026-10-22 — Bot settings gated to Stade Rochelais (UI grey-out + backend guard)

- Goal: the tickets-bot request modal is only meaningful for matches the bot can actually service — the scan covers the Stade Rochelais billetterie (upcoming home games) only. Greying encourages selection only; a backend guard prevents circumvention. User-validated choices: backend guard wanted, existing (orphaned) requests stay reachable for removal, English UI copy.
- Frontend `+page.svelte`: `BOT_SUPPORTED_TEAM_IDS = ['stade-rochelais']` + `isBotSupported(match)` / `isRequestable(match)` (extension note in comment); the "Ticket request" button is `disabled` unless the card is an SR home game **or** a request already exists for it (`requests`/`statuses` map), with a dynamic `title` → "The bot only covers Stade Rochelais home games for now." when greyed. `.bell:disabled` now `cursor: not-allowed` (rule already existed). Modal untouched — removal of orphaned requests flows through the normal path.
- Backend: new `matching::is_bot_covered_match(events, match_id)` — `id` in the snapshot, `team == StadeRochelais`, `status != Finished`, `i64`→`u32` range check; fail-closed (an empty cache accepts nothing). `PUT /api/requests/{match_id}` (`routes/tickets.rs`) guards before `upsert` via `calendar.snapshot()` → new `AppError::UnsupportedTicketRequest` → `400 unsupported_ticket_request`. `DELETE`/`GET` untouched (idempotent cleanup always available).
- `CalendarService::seed_events` (`#[doc(hidden)]`, test-only): `sync` is network-bound, so integration tests inject a synthetic calendar. Gotcha: `#[cfg(test)]` items are invisible from `tests/` — it must be a public (hidden) method. Unit test `seed_events_replaces_the_cache`.
- Tests: `tests/common` gains `calendar_team`/`home_event(home, away, id, status)` builders; `tests/routes.rs` gains `app_with_calendar(pool, events)` and every PUT-flow test now seeds SR home fixtures (ids 7/8/9 and 42/9000 keep their roles). New guard tests: other club's home + SR away → `400`, unknown id with a non-empty calendar → `400`, empty calendar → `400` (router built with plain `app()`, all bodies legal but refused by coverage). Auth-guard tests unaffected (extractors run before the handler body, no seed needed).
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green (18 suites, lib 44 incl. 2 new matching tests + seed test, routes 44 = 41 + 3 guard tests); `npm run check` (0 warning) + `npm run build` green.
- Remaining/later: when a second club parser lands, extend `BOT_SUPPORTED_TEAM_IDS` **and** `is_bot_covered_match` together (two places, deliberately — no config plumbing for a single client).

### 2026-10-24 — Repo slimming: fixtures gzipped, duplicate logo removed
- Motivation: the 4 live-captured HTML fixtures under `bot/parser/src/app/clubs/larochelle/fixtures/` weighed 338 KB raw — nearly the size of the whole tracked Rust source (381 KB) — polluting greps/diffs and the working tree.
- Option chosen (user-validated): **gzip the fixtures in-repo** over Git LFS (overkill for 4 files) and over slimmed synthetic fixtures (would sacrifice the real-page regression value: promo badges, disabled buttons, `drupal-settings-json` noise the parser must survive). Decompressed bytes are byte-for-byte identical to the previous captures.
- Mechanics: `gzip -9` in place (338 KB → 56 KB, −83 %); new `bot/parser/src/fixture.rs` — `#[cfg(test)] pub(crate) mod fixture` declared in `lib.rs`, `gz_html(include_bytes!(...))` helper (`flate2`/miniz_oxide, pure Rust; added to `bot/parser/Cargo.toml`) + 2 self-tests (round-trip, non-gzip panic); the six `include_str!` consts (`parse_match`, `parse_seat`, `match_manager`) became `static ... : LazyLock<String>` (decompression runs once per test binary), call sites now pass `&FIXTURE`. Round-trip fidelity verified: `gunzip -c` of each `.gz` hashes equal to `git show HEAD:` of the removed `.html`.
- Rule for future re-captures: new fixtures must be committed as `.html.gz` and loaded via `gz_html` — never re-introduce raw `include_str!` HTML.
- Logo dedup riding along (user-validated): `doc/assets/logo.png` and `frontend/static/logo.png` were byte-identical (same sha256, 575 KB each) — kept the `frontend/static` copy (served by the app via `/logo.png`, referenced by README and the auth/layout views), removed `doc/assets/logo.png`, updated the single textual pointer (`doc/specs/phase1.md:103`). Repo total 3.2 MB → 2.0 MB (−~35 %).
- No-frontend-change note: `.svelte-kit/non-ambient.d.ts` asset list untouched (regenerated artifact).
- Drive-by: `cargo doc --no-deps` had 1 pre-existing warning (commit 93bc8b0): `alerts.rs` `seats_html` doc linked the private `seat_html_row` via `[`seat_html_row`]` → rewrote as plain code formatting. Gate clean again.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo doc --no-deps` 0 warnings, `cargo test --workspace --jobs 2` all green (18 suites, 0 failed; parser 44 → 46 with the 2 helper self-tests).

### 2026-10-24 — Notification-only ticket request (`kind = "notify"`)

- Goal: let a user subscribe a single match to the resale-seats alerts **without** the (future) buy bot serving them — entered via a 4th radio option in the "Ticket request" modal.
- Storage (user-validated option A): a 4th `TicketKind` in `ticket_requests` rather than a separate alerts table — the row automatically becomes a receiver of the seats alerts (`pending_requesters` selects by status, not kind → same email/Telegram fan-out, same per-channel gates, same `ticket_offers` anti-doublon, zero notification-code change).
- Migration `0012_add_notify_ticket_kind.sql`: `0009`'s `CHECK`s are frozen in SQLite → full table rebuild (create `_new` with the extra branch `OR (kind = 'notify' AND quantity IS NULL AND max_price_cents IS NULL AND places IS NULL)`, copy, drop, rename, re-create the 2 indexes). Exercised by every `#[sqlx::test]`.
- Service: `TicketKind::Notify` + `TicketRequestInput::Notify` (unit variant, payloadless); `is_valid() → true`, `columns()` → all `None`. Route layer untouched — the `is_bot_covered_match` guard applies to notify like the other kinds (the bot can only alert about matches it scans). Rows keep `status = 'pending'` forever; on purpose, they are NOT expired by the scan loop (user-validated). Semantics note baked into the module header: the Phase 4 matcher must skip `kind = 'notify'`.
- Frontend: `TicketKind`/`TicketRequestInput` gain `'notify'`; `toTicketRequestInput` maps it to `{ kind: 'notify' }`; `toTicketRequestDraft` already passes `view.kind` through. The user's in-progress modal section had two bugs fixed: the option reused `value="group"` + `kind === 'group'` bindings (radio conflict with Group) → dedicated `value="notify"`/`kind === 'notify'`; error derivation returns `''` for notify (no fields to configure) and the warn-hint block was dropped (the hint text now mentions the bot won't buy).
- Tests: lib `is_valid`/`columns` cover Notify; `tests/tickets.rs`: notify upsert stores null payload columns, notify → buying kind switch works in place, `pending_requesters` includes a 4th notify subscriber (all payload `None`), CHECK rejects `notify` with a payload column; `tests/routes.rs`: `PUT {"kind":"notify"}` → `204` + `GET` lists it with null columns.
- Verified: `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` (18 suites: 44 lib, 17 tickets, 45 routes), `npm run check` (0 warning) + `npm run build` green.
- Remaining: exclusion of `notify` rows in the Phase 4 per-kind eligibility matcher (noted, future work).

### 2026-10-24 — `services/` layering: `channels/`, `bot/`, `accounts/`
- Goal: pure path rewrite to group modules into 3 subfolders (user-validated), reducing the 13-file `services/` root to 4 files + 3 folders. Same rationale as the 2026-10-14 "clean break" layering — no compatibility `pub use` re-exports. Zero behavior change, zero API change (pure file moves via `git mv`, history preserved).
- New layout:
  - `services/channels/`: the notification **transports** — `mailer.rs` (email/Resend + templates), `telegram.rs` (transport + account linking), `alerts.rs` (channel-neutral payloads consumed by both mailer and notifications). The fan-out logic (`notifications`) stays at the root as their consumer.
  - `services/bot/`: the scanner pipeline — `bot.rs` → `bot/mod.rs` (so `services::bot::spawn` and its test module keep their exact paths), plus `matching.rs` (encounter → match_id) and `resale.rs` (resale_links registry).
  - `services/accounts/`: the account domain — `auth.rs`, `waitlist.rs`, `email.rs`. Note: the `Email` type was NOT grouped with the mailer as one might expect — it is a registration-flow domain type used by `routes/auth.rs`, not a channel concern.
  - Root keeps: `notifications.rs` (fan-out consumer), `tickets.rs` (domain shared by routes + bot), `calendar.rs` (cache, zero internal deps), `state.rs` (wiring).
- Dependency audit first: real `use` lines separated from `[crate::services::…]` intra-doc links (doc links look identical in grep, sed must rewrite both); no cycles — everything stays one-way (bot → tickets/alerts/notifications, notifications → alerts, state → leaf modules).
- Rename mechanics: `git mv bot.rs → bot/mod.rs` (needs `mkdir bot` first), `git mv mailer.rs/telegram.rs/alerts.rs channels/`, `git mv auth.rs/waitlist.rs/email.rs accounts/`; new `mod.rs` (rustdoc `//!` header + `pub mod`s) in each folder; `services/mod.rs` header rewritten.
- Rewrite scope: ~60 sites across `src/main.rs`, `routes/{auth,admin,telegram,tickets,notifications,calendar}.rs`, `bin/create_admin.rs`, `services/{state,notifications,tickets,bot/mod,channels/telegram}.rs`, `tests/{common/mod,mailer,notifications,telegram,routes,resale,waitlist}.rs`; both `crate::` and `ovalbot::` prefixes (bin + tests import via the crate name).
- Gotchas hit: (1) `telegram.rs` calls `crate::services::auth::generate_session_token()` **inline** (no `use`) — found by full grep after the move; (2) intra-doc links in headers/tick-docs (`alerts.rs`, `mailer.rs`, `bot/mod.rs`, `tickets.rs`, `state.rs`…) must be rewritten too — `cargo doc --no-deps` is the only gate that catches them; (3) after `bot.rs → bot/mod.rs`, the old `use crate::services::matching;` lines become reimports of the now-sibling `pub mod`s (E0255) — dropped the redundant `use`s, kept the named items (`{ScanStatus, ScanTarget}`); (4) sed escape mistake duplicated `crateservices::` — caught by the trailing grep and repaired within the same commit; (5) `routes/auth.rs` import order shifted → one `cargo fmt` pass.
- Deliberately NOT done: moving `record_offers`/`pending_requesters`/`OfferKey` (`tickets.rs`) into `bot/` (they are bot-facing but the services split agreed they stay — separate decision if ever justified); eagerly importing sibling modules via `super::` — kept `crate::services::folder::module` style for consistency with the codebase.
- Verified after EVERY commit: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` 0 warnings, `cargo test --workspace --jobs 2` 233 passed / 0 failed (18 suites: 44 lib, 91 parser, 17 tickets, 45 routes, 7 resale, 7 mailer, 11 notifications, 6 mailer-transport, …). Frontend untouched.
- Commit ids: `e2d6647` (channels), `6b74abd` (bot), `681dc43` (accounts), plus this docs closure.

### 2026-10-21 — Fix: resales missed when a match card wears a promotional badge
- **Bug**: the bot logged `4 encounter(s), 0 seat(s)` while the UBB resale (`/fr/product/1357/revente_j7_24_25_oct_stade_rochelais_ubb`) was live with 3 seats. Root cause: the card's badge changed from `RUGBY` to **"DERNIÈRE MISE EN VENTE À 18H00"** (resale deadline), and `parse_match` let badges override the title unconditionally → `from_badge` mapped it to `Other` → the `nature == Rugby` scan filter dropped the card. `from_title` could not recover (requires a "stade rochelais" prefix; opponent-only titles fail). Triggers at the end of every match's selling window.
- **Fix (Option B — nature stops being a decision criterion)**:
  - `MatchNature::from_badge` now returns `Option<MatchNature>` — sport-naming badges ("RUGBY"/"BASKET") classify, promotional badges → `None`; `parse_match` falls back on `from_title` in that case.
  - `get_seats_from_matches(club)` (and `scanner::run_scan(club)`) dropped the nature parameter and filter: seat pages are fetched **only** for cards with an open `<a class="btn-resale">` (≤ 3 in practice), whatever their nature.
  - `matching::resolve` is now the sole arbiter: the `nature == Rugby` guard / `ResolveError::NotRugby` was replaced by `NotAMatch` + `is_not_a_match(title)` (marker fragments: repas, parking, xperience, visite, séjour, hospitalité, réception…). The old guard is still needed as an anti-alias — "BORDEAUX🍴REPAS D'AVANT-MATCH" resolved to UBB before (latent bug), now rejected up front.
- **Fixtures** (captured live 2026-10-21): `match_list_promo_badge.html` (UBB card with deadline badge + open resale, Bayonne/ÉVREUX buttons disabled) and `seat_page_resale_open.html` (UBB resale: 3 seats — 1×MACIF GH 44.00 € pack 33850/ticket 49432 + 2 duo tickets pack 33853). Gotcha: `parse_seat` yields **one seat per ticket** (3 from 2 packs) and the ticket map is a `HashMap` → seat order is random; assert order-insensitively.
- **Tests**: `from_badge_classifies_sports_and_ignores_promos` (encounter.rs), `promo_badge_falls_back_to_title_inference` + `fixture_promo_badge_ubb_keeps_resale_link` (parse_match), `get_matches_returns_every_card` (31) replacing the nature-filter suite, `open_resale_links_are_scanned_regardless_of_nature`. `matching.rs` gained `rejects_non_match_cards` (repas → `NotAMatch`) and `resolves_promo_badge_card_despite_other_nature` (UBB as `Other` → `Ok(101)`). OvalBot lib 43 tests, parser lib 58.
- **Smoke (live, 18:54)**: `bot scan: 31 encounter(s), 5 seat(s) on resale, 5 new` — UBB mapped `event_id=Some(11864)` with its 3 seats logged at info, **Bayonne resale reopened mid-smoke and was caught too** (`Some(11877)`, 1 seat), Denain (basket) scanned then dropped (`event_id=None`); repas/xperience cards rejected via markers; next scan `0 new` (anti-doublon). The missed-ticket bug is fixed end-to-end.
- Durable note: the UBB resale deadline was 18:00 that day — scans after 18:54 may find it closed; the structural fix holds for every future deadline badge.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green.

### 2026-10-19 — Bot scan logic moved out of `main.rs` (`src/services/bot.rs`)
- Goal: keep `main.rs` down to pure wiring (server + DB + spawns), consistent with the layered `src/` convention — the bot loop, seat diff and env helpers were business logic living in the binary.
- New `src/services/bot.rs`: `pub fn spawn(calendar: Arc<CalendarService>)` (the old `spawn_bot_scan_loop`, no API change — `main()` now calls `services::bot::spawn(state.calendar.clone())`) + private `env_flag`/`env_u64`, `SeatKey`, `collect_seat_keys`, `log_scanned_encounters`. Helpers stay module-private (safer than a speculative `common/env.rs` — only the bot parses `1`/`true` flags today; promote later if a second consumer appears).
- Code moved verbatim, zero behavior change (per-seat `new seat on resale` line is currently `info`, only fires for seats absent from the previous scan; resolution `Ok` arm stays silent, `event_id` rides on the seat lines).
- Tests moved with the code from the bin suite to the lib: `services::bot::env_helpers_tests` (2) + `services::bot::tests` (5 seat-diff suite, same names) — bin suite is now empty, lib unit tests 28 → 35.
- Tracing target changes from `ovalbot` to `ovalbot::services::bot` — the default `ovalbot=info` filter still matches (verified).
- Pre-existing mismatch left untouched (to reconcile separately): code defaults `BOT_ENABLED=true` + `BOT_SCAN_INTERVAL_SECS=60` vs README `false`/`300`.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --jobs 2` all green; smoke (`DATABASE_URL=sqlite:///tmp/ovalbot-smoke.db RUST_LOG=ovalbot=info`) shows `bot scan enabled: every 60s`, `listening`, then `bot scan: 5 encounter(s), 0 seat(s) on resale, 0 new since last scan` on the live billetterie. Note: `/tmp/opencode` is root-owned on this box — disposable DBs go to `/tmp` directly.

### 2026-10-24 — Seats alerts gated to explicit `notify` subscriptions
- Goal: the resale-seats alerts should fire only for users who **selected the notification option in the frontend** (`kind = "notify"`, the « Match tickets notification » radio of the request modal), not for every buyer. Previously `pending_requesters` alerted every `pending` requester regardless of kind — a Single/Duo/Group buyer was silently subscribed to alerts they never asked for.
- Change (one SQL line): `tickets::pending_requesters` now filters `AND tr.kind = 'notify'`. Buying kinds (`Single`/`Duo`/`Group`) are never alert candidates; serving them is Phase 4's job. `notify` rows stay `pending` forever (2026-10-24 decision), so the `status = 'pending'` filter costs them nothing.
- Docs aligned: `tickets.rs` module header (alerts vs buying are two separate universes), `PendingRequester` doc (contact + gates of an alert subscriber; the raw per-kind payload columns stay in the struct for the future matcher but are now always `None`), `pending_requesters` contract, `notifications.rs` module header + `notify_new_seats` (recipients = explicit subscriptions; buying kinds silently excluded by the query), log strings (`failed to load alert subscribers`, `seats alert processed for notify subscribers`).
- Behavior note: deployed as-is, existing Single/Duo/Group requests stop receiving alerts immediately (no backfill migration — Option B's per-request checkbox was considered and rejected for now; revisit if the "buy or alert" per-request question returns).
- Tests: `tests/tickets.rs` — `pending_requesters_lists_only_notify_subscriptions` (4 kinds upserted on the match, exactly 1 candidate: the notify row, with contact/telegram/gates/payload assertions; a buying request on match 42 must not leak in), non-pending and match-scoping tests switched to notify fixtures. `tests/notifications.rs` — per-channel + preferences fixtures switched to `TicketRequestInput::Notify`, new `notify_new_seats_ignores_buying_kinds` (Single buyer with linked Telegram → no send at all). Counts: notifications 11 → 12, tickets 17 (same count, rewritten).
- Frontend unchanged (the option and wire shape existed already); README unchanged (it never described the alert recipients).
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` 0 warnings, `cargo test --workspace --jobs 2` all green (18 suites).

### 2026-10-24 — Proxy management removed entirely (direct connections only)
- Goal: drop the whole `bot/` proxy pool (user-validated "suppression complète"). No behavior change for the deployment: with `PROXY_ENABLED=false` (everywhere — compose, `.env.example`, README default) `retry_with_proxy_mode` short-circuited to a direct connection **before** touching the pool or the ProxyScrape API, so the feature was dead code; the Rotating/Sticky modes only existed to keep home + seat polls on the same pooled proxy and collapse into one identical constructor call.
- Deleted `bot/parser/src/interface/curl/proxy/` (3 files, ~630 lines): `ProxyMode`, `Proxy`/`ProxyManager` (pool from `PROXIES_FILE` file or the free ProxyScrape API fallback), `retry_with_proxy_mode`, the `LazyLock<ProxyManager>` + `AtomicBool` globals, `set_proxy_enabled` and their 16 tests.
- `web.rs`: `WebClient` lost the `proxy_mode` field, `set_proxy_mode()` and the retry closure — `fetch_html(url)` is now a plain curl `Easy` call (no `easy.proxy()`), adjusted timeouts/redirect/`effective_url` untouched. `WebClient::new()` takes no argument + gained `Default`.
- `match_manager.rs`: `get_home_encounters`/`get_seats_for_encounter` build `WebClient::new()` (was `Rotating`/`Sticky`); the sticky-pass comment rewritten to "one client serves all the links polled during the same pass".
- `src/services/bot/mod.rs`: removed the `set_proxy_enabled(env_flag("PROXY_ENABLED", false))` wiring, its import and the doc sentence; `env_flag` itself stays (still used by `BOT_ENABLED`).
- Config/docs: `PROXY_ENABLED`/`PROXIES_FILE` rows dropped from `docker-compose.yml`, `.env.example` and the README table; `/bot/proxies.txt` entry dropped from `.gitignore` **and the local file deleted** (it held real user:pass@ip:port credentials, useless without the feature — user decision). Headers touched: `curl/mod.rs` ("page fetching"), `interface/mod.rs` ("HTTP client").
- Untouched by design: the `curl` dep and the Docker packages (`libcurl4-openssl-dev`, `libcurl4`, `libssl3`) — the direct GET transport still uses `Easy`; frontend vite `/api` proxy unrelated.
- Trade-off accepted: no rate-limit escape hatch if the shop throttles the Pi's IP — a future proxy (likely reqwest-based in Phase 4B) would be a fresh decision, not a re-enable.
- Tests: parser lib 61 → 44 (−16 proxy, −1 `set_proxy_mode_updates_the_client`; the 3 remaining `web.rs` tests switched to `WebClient::new()`). Workspace otherwise unchanged.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps`, `cargo test --workspace --jobs 2` all green; live smoke (`BOT_ENABLED=true RUST_LOG=ovalbot=info`) shows `bot home refresh cards=30 links=2 new=2` over direct connections, zero `[PROXY]` lines (disposable DB cleaned up).

### 2026-10-25 — Telegram seats alert: house design (HTML parse mode)
- Goal: user-provided message design for the resale-seats Telegram alert — `🏉 Stade Rochelais` header, 16-dash `━` divider (counted byte-for-byte from the user's sample: 16), `🆚 {opponent}` + `📅 {date}` block, `🟢 Nouvelles places :`, clickable `🔗 Accéder à la revente` CTA, then one `  • {full_name} — {price}€` bullet per seat (2-space indent, no space between price and `€`). The seat line keeps the **site's own `full_name` text verbatim** — tribune + position exactly as displayed, no category (user removed the `[CATÉGORIE N]` prefix during sign-off; first cut carried it, then `category` was dropped from `SeatBrief` entirely) — achievable only by carrying `full_name` into the alert payload (previously dropped in `bot/mod.rs`'s `SeatBrief` construction).
- `alerts.rs`: `SeatBrief` gained `full_name`; new `SeatAlert::telegram_text()` (const `DIVIDER` + private `escape_html` for `&`/`<`/`>`/`"` — applied to opponent/date/full_name/price/link, the fragment must stay valid `parse_mode: "HTML"`). Degrades: empty link → no CTA line. `seats_listing()`/`seats_html()` unchanged → email untouched.
- `telegram.rs`: `OutgoingMessage` gained `parse_mode: Option<&'static str>` (`skip_serializing_if = "Option::is_none"`); trait `Telegram` gained `send_message_html` (plain `send_message` unchanged — match-scheduling texts and webhook replies stay raw text); `TelegramClient` factored a private `post(body)` + an injectable `base_url` (`with_base_url`, test-only, same pattern as `ResendMailer`).
- `notifications.rs`: the hand-built text (shared with the email plain text) is replaced by `alert.telegram_text()` sent via `send_message_html`.
- Tests: 3 new `alerts.rs` units (exact-format render incl. `\x20` trick for the 2-space bullet starts, missing-parts tolerance, HTML escaping); `tests/notifications.rs` fixtures gained `full_name` with bullet/CTA assertions; `tests/telegram.rs` gained 3 transport tests against an in-process axum mock (`mock_bot_api`) — plain send carries no `parse_mode`, HTML send sets `"HTML"`, non-2xx → `TelegramError::Api`. Gotchas: axum 0.8 `/{*path}` captures **without** the leading slash (and Telegram's URL is `bot{token}` with no separator → `bottest-token/sendMessage`); clippy `type_complexity` on the mock slot → `type CapturedRequest`/`type CapturedSlot` aliases; the working tree briefly went inconsistent (struct fields hand-removed while code still referenced them → E0609) and was rebuilt around the no-category target.
- Preview: rendered via a throwaway `examples/render_telegram_preview.rs` (deleted, examples dir removed) — `cat -A` byte check confirms the exact layout with fixture seats.
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` 0 warnings, `cargo test --workspace --jobs 2` green (228 passed / 0 failed, 18 suites; lib 47 incl. 3 new, telegram 9 incl. 3 new).
- Remaining: real Telegram end-to-end check still pending (only Noop/mock transports exercised) — watch the first open-resale alert on a linked account.

### 2026-10-24 — Log timestamps in Paris time (`Europe/Paris`)
- Goal: user request — terminal logs carried the tracing default (`SystemTime`, UTC, `Z` suffix); they should read Paris time.
- `tracing-subscriber` 0.3.23 has **no `jiff` feature** (only `chrono`/`time` built-ins; checked docs.rs) → `chrono` route needs system tzdata (absent from the `debian:trixie-slim` runtime image) and `time` cannot resolve `Europe/Paris` → one new dep **`jiff` 0.2** (embedded tz database, DST handled in-Rust, zero system dependency) and a small custom timer.
- `src/main.rs`: `ParisTime(TimeZone)` implementing `FormatTime` over `format_paris(Timestamp, &TimeZone)` — `ts.to_zoned(tz).strftime("%Y-%m-%dT%H:%M:%S%.3f%:z")`, i.e. RFC 3339 with millis + offset (`2026-10-24T15:00:03.597+02:00`) instead of UTC `Z`; wired via `.with_timer(...)` at subscriber init with `TimeZone::get("Europe/Paris").unwrap_or(TimeZone::UTC)` (fail-soft: a stripped tzdb degrades to UTC, never to a compile error; created once at startup).
- Note on jiff 0.2 APIs hit in this session: `Timestamp::from_string` no longer exists (use `"…".parse::<Timestamp>()`), `TimeZone::fixed(offset)` is infallible, and `strftime(..).to_string()` is already `String` (Display swallows errors; harmless here since the format is fixed and representable) — plus a `Writer` import from `tracing_subscriber::fmt::format::Writer`.
- Since the timestamps come from the subscriber, **everything** switches at once: `ovalbot`, `tower_http`, and the parser's `log::` messages bridged through `tracing-log`.
- Tests (bin suite 3): fixed-timestamp formatting — winter `+01:00` (CET), summer `+02:00` (CEST), UTC fallback via `TimeZone::fixed(Offset::UTC)` — all asserting exact strings.
- README: one sentence under Backend ("Log timestamps are rendered in Paris time…").
- Verified: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo doc --no-deps` 0 warnings, `cargo test --workspace --jobs 2` green (18 suites); live smoke (`BOT_ENABLED=false`, disposable DB) shows `2026-10-24T15:00:03.597+02:00 INFO … listening` for 13:00:03 UTC — exact match with `date` CEST output.
