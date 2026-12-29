# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.1.2] - 2026-12-29

### Added

- Mount Busyport git configuration (`~/.config/busyport`) read-only into Busyport `docker-ide` devcontainers via `DEVBOX_GIT_MOUNT` and `runArgs`, with documentation for recreating existing containers to apply the mount. (88b15ab)
- Add Makefile shortcuts for `dev`, `up`, `shell`, and `rebuild` (`dev-update`). (e85714e)
- Support the Busyport Rust image in the devcontainer: preserve rustup proxies and Cargo cache paths, install rustup only when absent, and default to toolchain 1.100.0. (fb687b1)
- Add benchmarks for replaying discovery through a confirmed mock cart with SQLite and latency profiles, evaluating incremental UTF-8 decoding against whole documents, and reporting V2 latency, CPU, and memory results with replay limits. (e582451, 794662c, 8064cc7)
- Document shop credential storage and usage, and describe automatic cart additions and manual payment in the terms. (07d6756, 3babb44)
- Add tests covering unknown cart verdict handling and atomic rollback when a second ticket purchase fails. (1c9e640, 0b6f7bf)

### Changed

- Use the Busyport Rust image in the Docker builder stage. (c1b6df7)
- Drop the literal `devbox-home` volume mount from `devcontainer.json`; variant-specific tool-state volumes are now provided by the image label. (fb687b1)
- Update `.env.devbox.example`, `README.md`, and `AGENTS.md` to document the Busyport Rust image and record validation on `dev/jfi`. (fb687b1)

### Fixed

- Bound checkout login and cart POST requests without replaying them. (c234227)
- Distinguish unknown cart verdicts in logs. (fb38f8e)
- Persist private cart alerts and retry pending notification channels. (b4918ab)
- Render interrupted cart alerts correctly. (f47b0c5)
- Preserve cached calendar events on empty synchronization. (21dca45)
- Promote admin users only after deleting an active account. (b6337fe)
- Forward quiet hours configuration in Compose. (0418236)
- Clarify retry instructions after checkout failures on the home page. (cd29678)

### Performance

- Borrow Drupal settings and cache the slider selector in the parser. (3369267)
- Overlap scanner discovery with a validated read of the oldest listing, and overlap two anonymous reads while keeping checkouts ordered. (c095f0f, aa6d12b)
- Add SQLite indexes covering active claim counts and ordered pending buyers. (cc97464)
- Insert resale offers in atomic batches of 100. (6f4e981)
- Reuse a single resale DOM for pack validation, settings, and slider handling. (e8702ab)
- Reuse anonymous scan connections and negotiate gzip for listing pages. (d1fc9ff)
- Reuse seat selectors and prepare atomic resale packs once per wave. (6e1b8fe)
- Measure cart refresh and submission durations, and log shop login duration. (31c0e48, 4b32c8c)

### Release

- Bump version to 1.1.2. (7435d3f)

## [1.1.1] - 2026-12-17

### Added

- devbox: add `--pull-base` flag to `devbox-up.sh` to refresh the configured `DEVBOX_BASE_IMAGE` before launching the devcontainers CLI; forward an optional DeepSeek key via `devcontainer` `runArgs`; ignore `.ai.env` (c5ff0d3)
- devcontainer: default the base image to Ubuntu 24.04 with the OvalBot toolchain; add an opt-in Busyport overlay for extra terminal/editor tooling without adding CI dependencies (e323cb8)

### Changed

- auth: offload and bound concurrent Argon2 jobs (934c14c)
- bot: index borrowed fresh seat keys (633ce68)
- ci: make the local devbox env file optional and checkout-relative (94c5031)
- devcontainer: rely on Busyport image metadata for SSH agent configuration and the startup hook, keeping `devcontainer.json` lean (e323cb8)
- Bumped dev dependency `vite` from 8.3.4 to 8.4.4. (620e098)
- Bumped indirect dependency `cookie` from 0.18.2 to 0.18.3. (b4921f3)

### Fixed

- bot: dispatch cart and resale alerts through bounded supervised queues  (a9dc6fe)
- bot: fall back to a 60s period when scan periods are zero  (e965144)
- calendar: scope claimed seat totals to the viewer  (006f2d0)
- checkout: fence stale plans and concurrent order mutations  (a0d3233)
- checkout: recheck quiet hours before login and before each cart POST  (c780dda)
- home: refresh order and payment state before editing  (bdfa04a)
- home: keep known requests on failure and offer recovery  (92dd0ed)
- home: ignore out-of-order match responses  (4a5ed0f)
- mailer: bound connection and delivery timeouts  (ac0d4d9)
- parser: require pack-specific Drupal cart confirmation  (3439cc5)
- parser: resolve yearless resale dates across seasons  (6b37e04)
- purchases: require duo seats exactly two apart in one known row  (1a9fc0a)
- purchases: reject ambiguous and overflowing prices  (11ecea8)
- tickets: replace changed orders and release unpaid holds atomically  (1449b1c)
- tickets: expire unpaid packs and confirm partial purchases explicitly  (8f16acf)
- tickets: record resale waves atomically  (4618b6d)

## [1.1.0] - 2026-11-22

### Added
- `tickets/bot` : the ticket requests of finished matches are expired
- `services/rate_limit` : brute-force guard on the public auth endpoints —
  `/api/register` is limited to 3 attempts per hour per client and
  `/api/login` to 5 refused credentials per 15 minutes (a success resets the
  count).
- `feedback` : the `/feedback` page (link in the site footer) lets active
  users submit a bug report or an improvement suggestion.
- `calendar` : `GET /api/teams/{team}/matches` now enriches each `MatchView`
  with the bot's resale statistics — `stats.seats_seen` (distinct seats ever
  seen on the match's resale, from `ticket_offers`; `null` when never seen)
  and `stats.seats_claimed` (seats of that listing already taken in a user's
  cart) — displayed in the ticket request modal.
- `.devcontainer/devbox` : personal docker image with generic tools
- `bot/purchases` : the matcher now serves `duo` requests.
- `telegram` : admin user can set a bot token and a chat id that will
  broadcast all its notification into a telegram channel if he want to
- `bot/checkout` : the `resale churn` log now carries the exact `SeatGone`

### Changed
- `deps` : bump `reqwest` 0.12 → 0.13.5 (`rustls-tls` → `rustls`, plus the
  `form` feature needed by the Telegram `setWebhook` call), `jiff` 0.2 → 1.0
  (`Timestamp::to_zoned` → `to_zoned_datetime`) and `aes-gcm` 0.10 → 0.11
  (`Aes256Gcm::new` now takes the key from `&[u8; 32]`).
- `frontend` : the resale statistics shown in the ticket request modal
  (`seats_seen` / `seats_claimed`) are silently refetched when the modal
  opens, so the numbers are no longer stale if the bot claimed seats while
  the page was open.
- `toolchain` : Rust pinned to `1.100.0` in `rust-toolchain.toml`, in the dev
  container image and in the production build image (`rust:1.100-slim`).
- `bot/parser` : drop the unused `openssl` dependency and move the test-only
  `flate2` one to `[dev-dependencies]` (new cargo `unused_dependencies` lint).
- `frontend/` : bump @sveltejs/adapter-static from 4.0.0 to 4.0.1 in /frontend
- `frontend/legal-notice, frontend/privacy` : changed contact email and
  hosting provider (from personal RPI to OVH hosted VPS).
- `channels/alerts` : alert's type division in several files to make reading
  and maintaining easier.

### Fixed
- `bot/checkout` : a rejected add-to-cart now logs a fingerprint of the AJAX
  response (size, pack id, success markers, short snippet) so a false negative
  from `pack_added` can be diagnosed from the normal logs.
- `bot/scan` : the purchase phase now runs **before** the seats alerts.
- `telegram` : all Bot API calls are bounded by a 5 s total / 3 s connect
  timeout and log their elapsed time when slow, instead of waiting indefinitely.
- `bot/purchase` : identify Pelouse seats by their unit price (`15.00 €`)
  instead of the category label.
- `quiet_hours` : Hours windows detection to disable the purchase function
  during the night so that the bot can perform checkout when user is asleep.
- `ci` : setup explicit DNS so that pull ubuntu packets is working.

## [1.0.0] - 2026-11-04

### Added

- `bot/parser` : logging checkout using dupral extraction.
- `common/crypto` : new modal for user registration that will get stored
  using AES encryption.
- `bot/purchase` : matching parsed seats and requests from user to
  trigger the PlanCheckout.
- `bot/parser/test` : real case pelouse seat composition for testing
  purpose. This is to improve the overall bot testing and operating
  in real case scenario.
- `services/bot/checkout` : move PlanCheckout to real add to cart
  operation using user credential.
- `bot` : new parameter that enables full checkout exchange capture
  to get more context whether there is an issue or not in the add to
  cart process.
- `bot/parser/test` : regression tests to avoid falling into the prefix
  error again.
- `mailer/cart_reader` : CTA now points to the match resale ticket link
  so that the user only needs to connect itself to pursue the purchase.
- `services/tickets` : user actions on a closed request from the ticket
  request modal — confirm the purchase (`accepted → purchased`) and retry
  (`accepted|failed → pending`, releasing the seats the bot had claimed so
  the matcher can serve the request again). New routes

### Changed
- `rustls` : update from 0.23.45 to 0.23.46.

### Fixed

- `README` : add sudo to command for creating the data base folder.
- `bot/services/checkout` : more robust checkout operation by better
  management of the seat state.
- `bot/parser` : use html extractor to detect seat gone in addition
  of the missing machinery that is required to perform a dupral request.
- `bot/services/checkout` : Checkout out ticket in packs instead. Tickets
  are sold in pack and not in single id format. So we need to get the pack
  id to communication with the resale website.
- `bot/parser` : navigates durpal settings as a json to avoid getting MissingContext
  error.
- `bot/parser` : fix wrong prefix that produced a false link.
- `bot/purchase` : First serve the seat that just appears to avoid
  trying purchase one from a list that has been taken beforehand.
- `services/bot/checkout` : les alertes panier rapportent la progression
  cumulée (`claimed/total`, lue dans `ticket_offers`) au lieu du seul delta
  de la vague.
- `crypto` : use HKDF-SHA256 to prevent a bare SHA-256 and so that we will
  be able to use the same AES key later on in the code without compromising
  overall bot security.

## [0.3.2] - 2026-10-26

### Added

- `doc/SQL_HELPERS.md` : useful SQL queries to inspect the SQLite tables
  that list all the resale tickets that have been scanned.
- `cargo` : jiff to manage log timezones (Paris).
- `frontend/routes/` : legal notice page, privacy policy page and terms
  of service page.
- `ci/deploy.yml` : x86_64 image deployment.

### changed

- `frontend/footer` : Add link to the version that redirects user to the
  project's GitHub repository.
- `Telegram` : add `telegram_text` to create a better looking Telegram messages.

### Fixed

- `frontend/page.svelte` : Page title remains "Ovalbot" when user is on the
  main page. No more unwanted changes when user navigates elsewhere.

### Removed

- `frontend/parge.svelte` : Bot settings from admin panel because that doesn't
  make sense for the moment.

## [0.3.1] - 2026-10-24

### Fixed

- `test/` : .HTML compression to avoid getting too much .HTML code flooding the repo code
  language statistics.

## [0.3.0] - 2026-10-24

### Added

- `frontend/src/lib/TicketRequestModal.svelte`, `src/services/tickets.rs` : Kind `notify`
  for the ticket request modal and in the tikcets pending requesters list so that the
  bot only notifies the user without adding it to basket.
- `src/routes/tickets.rs` : ticket-request API — `PUT` / `DELETE /api/requests/{match_id}`
  to transmit and remove the user's request (single / duo / group with max price), and
  `GET /api/requests` to list the current user's requests.
- `migrations/0009_create_ticket_requests.sql`, `src/services/tickets.rs` : SQLite
  persistence for ticket requests.
- `bot/parser`, `bot/scanner` : import of the resale bot — scrapes the Stade Rochelais
  billetterie and exposes the found seats to the main crate.
- `src/services/matching.rs`, `calendar::DateWindow` : resolver mapping a scraped
  billetterie encounter to the calendar's stable LNR match id (title inference +
  date-window overlap, tolerating week-end ranges)
- `migrations/0010_create_ticket_offers.sql`, `src/services/notifications.rs` : new seats
  are recorded durably (no repeat on restart or later scans) and notified to users with a
  pending request on the match, via email and/or Telegram.
- `migrations/0011_create_resale_links.sql`, `src/services/resale.rs` : resale links
  discovered on the billetterie home page are persisted and polled directly.
- `doc/SQL_HELPERS.md` : gathered the useful SQL queries to inspect the SQLite database.

### Changed

- `services/` : refactor services into modules to make the repo easier to navigate.
- `frontend/src/lib/TicketRequestModal.svelte` : cleaner rewrite with exclusive modes
  (single / duo / group), and existing requests are now loaded at page startup so the
  modal is prefilled and locked requests cannot be modified.
- `frontend/src/routes/+page.svelte`, `src/routes/tickets.rs` : ticket requests are now
  only accepted for Stade Rochelais games.
- `src/services/alerts.rs` : alert payloads (`MatchAlert`, `SeatAlert`, seats listing)
  moved out of the mailer so email and Telegram share them.
- `templates/seats_alert.html`, `src/services/mailer.rs` : redesigned seats-alert email.
- `src/services/notifications.rs` : seats alerts are now sent on both channels.
- `bot/`, `calendar/`, `src/` : documentation campaign — rustdoc on every function,
  struct and module (including the imported bot crates).
- `.devcontainer/Dockerfile`, `Dockerfile` : update the Debian/Ubuntu base images.
- `.github/workflows/release.yml` : CI/CD release management on tags of the main branch.

### Fixed

- `templates/seats_alert.html`, `src/services/mailer.rs` : mobile seats-alert email
  now is responsive and doesn't break to the next line the price column.
- `src/services/matching.rs`, `bot/parser` : wrong match identification — a promotional
  badge on a match card ("DERNIÈRE MISE EN VENTE…") used to override the title, causing
  live rugby reservations to be skipped from the scan; badges no longer take precedence
  and non-match cards (repas, parking…) are rejected explicitly instead of being aliased
  to a nearby match.

### Removed

- `bot/` : The bot scanner of resale tickets doesn't includes proxies anymore.

## [0.2.0] - 2026-10-15

### Added
- `services/telegram.rs`, `router/telegram.rs` : Add Telegram webhook route and set notifier to send messages via a telegram bot.
- `.ignore` : Add ignore file for IDEs.
- `SECURITY.md` : Add security policy.
- `tests/router.rs`, `tests/mailer.rs` : Better mailer and router tests to improve overall coverage.
- `page.svelte` : robot modal for future usage to allow user to give the bot instructions.

### Changed
- `services/`, `common/` : Split services and common code into separate modules to make it easier to read and navigate into the project.
- `frontend/src/` : Refactor frontend main page layout by extracting the two modals in separates files.

### Fixed
- `vite.config.ts` : Listen to all the interface so that the host can connect to the server that is operating inside the devcontainer.

## [0.1.3] - 2026-10-12

### Fixed
- `calendar/lnr.rs`, `calendar/schedule.rs` : match alerts now key on the **LNR match id**
  (`feuille-de-match` link) instead of a positional index, so reordering a journée no
  longer notifies the wrong fixture. `diff` also verifies both events are the same match.
- `migrations/0005_clear_match_notifications.sql` : clears subscriptions stored with the
  old positional ids (test phase).

## [0.1.2] - 2026-10-11

### Fixed
- `auth.rs` : set cookie's secure attribute to true ([#5](https://github.com/ficaud/Ovalbot/security/code-scanning/5)).
- `calendar/lnr.rs` : fix fixtures `.html` captured files size for `lnr.rs` tests.

## [0.1.1] - 2026-10-11

### Added
- `LICENSE` : GPLv3.0 license.
- `README.md` : badges for CI/CD, deployment, and coverage.
- `codecov.yml` : CI now perform a coverage report.

### Changed
- `deploy.yml` :Image deployment now only takes the semver norm and latest in main branch (and for tags), there is also the '<branch-name>` name.
- `src/, calendar/src/` : More comments on everything to get better understanding of the code.

### Fixed
- `SvelteKit` : update to version (from dependabot)
    - Updates cookie from 0.6.0 to 2.0.1
    - Updates @sveltejs/adapter-static from 3.0.10 to 4.0.0
    - Updates @sveltejs/kit from 2.70.3 to 3.0.1
- `auth.rs` : hard-coded cryptographic ([#1](https://github.com/ficaud/Ovalbot/security/code-scanning/1), [#2](https://github.com/ficaud/Ovalbot/security/code-scanning/2), [#3](https://github.com/ficaud/Ovalbot/security/code-scanning/3), [#4]() and [#5](https://github.com/ficaud/Ovalbot/security/code-scanning/4)).

## [0.1.0] - 2026-10-11

### Added
- `frontend/` : SvelteKit static single-page app (Svelte 5, `adapter-static`) with
  login/register, home (active vs waitlist), admin panel (list/activate/delete users),
  match calendar and per-match notification toggle; typed API client in `src/lib/api.ts`.
- `migrations/` : SQLite migrations embedded at runtime with `sqlx::migrate!()`
  (`users`, `sessions`, `match_notifications`, welcome-email marker).
- `src/` : Axum backend — user accounts (register/login/logout/me), admin user
  management, waitlist promotion, welcome emails and match schedule alerts via Resend,
  and TOP14 calendar sync.
- `calendar/` : Rust library that scrapes TOP14 match date/time from the LNR website
  and diffs consecutive snapshots to emit `Scheduled` changes for alerting.
- `templates/` : HTML email templates (`welcome.html`, `match_alert.html`) loaded at
  startup (env `TEMPLATE_DIR`) with `{{var}}` placeholders, so the mailer can send
  styled emails that are easy to evolve without a rebuild.

