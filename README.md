# Expense Tracker

Modern full-stack personal expense & income tracking application with reporting, budgeting primitives, subcategory analytics, import/export, tagging and password sign-in. Built with a Rust API and MCP server and a React (Vite) frontend. Focused on developer ergonomics, accessibility, and real-world features (tags, filters, reports).

---
## Quick Links
- Project: https://github.com/mishraomp/expense-tracker
- Roadmap & Specs: `specs/`

---
## Table of Contents
1. Overview
2. Core Features
3. Architecture & Folder Structure
4. Tech Stack
5. Local Development Setup
6. Environment Variables
7. Database & Migrations
8. Authentication
9. Disaster Recovery
10. Data Model Summary
11. Reports & Analytics
12. Import & Export
13. Testing
14. Accessibility & UI
15. Performance & Notes
16. Roadmap
17. Contributing
18. License

---
## 1. Overview
Expense Tracker helps manage personal finances by storing expenses and incomes in a structured way. The app provides category/subcategory organization, tag-based filtering, multi-field table sorting, CSV import/export, and charts for reporting.

This README documents the current, implemented behavior. Sections indicate features implemented vs. in-progress.

---
## 2. Core Features (Implemented)
- Expense & Income CRUD endpoints and UI
- Tagging: create tags per user and associate them with expenses (backend models + frontend Tag UI)
- Category & Subcategory management
- Multi-field sorting on the Expenses table (default: Amount desc, Date desc) using TanStack Table
- Filters: category, subcategory, tag filters, item name, date range
- Pagination and totals with server-side pagination
- CSV import pipeline with De-duplication migration/logic
- Reports: Yearly/Monthly Income vs Expense chart and drill-down subcategory pie
- Attachments: Uploads and linking to expenses
- Authentication: password sign-in inside the API, with a session cookie

Partially implemented / In-progress
- Budgeting: data models include `budgetAmount` and `budgetPeriod`, with UI and analytics planned
- Budget variance & alerts: ideas on roadmap

---
## 3. Architecture & Folder Structure
```
expense-tracker/
├── backend-rust/     # API (axum, sqlx); it also serves the web app
│   └── migrations/   # Flyway SQL migrations
├── mcp-server-rust/  # MCP server
├── frontend/         # React, Vite
├── docker/           # Database init and backup job
└── specs/            # design docs and ADRs
```

---
## 4. Tech Stack
- Backend: Rust, axum, sqlx, PostgreSQL 19, Flyway
- Frontend: React 19, TypeScript, Vite, TanStack Query/Table/Router, React Hook Form, Astryx design system (Matcha theme), Sass, Chart.js
- Dev Tools: Podman or Docker Compose

---
## 5. Local Development Setup
Prereqs: Node.js (LTS), Rust, Podman or Docker, PowerShell 5.1+ (on Windows)

Start the database, the API and the web app, then set a password (see § 8):
```powershell
podman compose up -d postgres flyway api
# Visit http://localhost:3000
```

To work on the API, stop the `api` container and run it from the source:
```powershell
cd backend-rust
cargo run
```

Frontend (development):
```powershell
cd frontend
npm install
npm run dev
# Visit the address that it shows. It sends /api to port 3000
```

---
## 6. Environment Variables
- `.env` (read by Compose): `DB_USER`, `DB_PASSWORD`, `DB_NAME`, `DB_PORT`, and `RCLONE_REMOTE`, `RCLONE_BACKUP_FOLDER`, `BACKUP_RETENTION_DAYS` (see § 9)
- `backend-rust/.env`: API settings, see `backend-rust/README.md`
- `mcp-server-rust/.env`: MCP server settings, see `mcp-server-rust/README.md`
- `COOKIE_SECURE`: `true` limits the session cookie to HTTPS. Set it when the app is not on localhost

Never commit secrets to the repository.

---
## 7. Database & Migrations
The schema comes from the Flyway SQL migrations in `backend-rust/migrations/`. Add a new `V*.sql` file and run:
```powershell
podman compose up -d flyway
```
Do not edit a migration that has run.

---
## 8. Authentication
The Rust API has its own sign-in. There is no sign-up page. Users are managed with a command that asks for the password.

Set or change the password of an existing user. Without an email, it uses `MCP_LOCAL_BYPASS_USER_EMAIL`:
```powershell
podman exec -it expense-tracker-api /app/expense-tracker-api set-password
```

Add a user, for example on a new database:
```powershell
podman exec -it expense-tracker-api /app/expense-tracker-api create-user you@example.com
```

- Passwords are stored as Argon2id hashes. A new password ends all open sessions of that user.
- A session lasts 30 days. The browser keeps it in an `HttpOnly` cookie, and the database keeps only a hash of it.
- After 5 wrong passwords, each new try has to wait, for up to 60 seconds.

---
## 9. Disaster Recovery
The `pg-backup` service backs up the **entire Postgres cluster** (one `pg_dumpall` of every database, not just the app database) to Google Drive via `rclone`, and can restore from any specific prior backup.

`pg-backup` is a **job container**: it has no `restart` policy and isn't part of the app's normal running set — its image `ENTRYPOINT` is `/scripts/backup.sh` directly, so every run does one thing and exits. Run it with no args and it backs up; run it with `--restore --date=...` and it restores. There's no in-container scheduler (no cron) — see "Running backups" below for how to get recurring backups.

### One-time setup
1. Build the backup image once (and again after any change to `docker/postgres/backup/Dockerfile` or `backup.sh`):
   ```powershell
   docker build -f docker/postgres/backup/Dockerfile -t expense-tracker-pg-backup:latest docker/postgres/backup
   ```
2. Configure Google Drive access — create `docker/postgres/backup/rclone.conf` **before** ever running `docker compose run --rm pg-backup` (Docker/Podman otherwise creates an empty directory at that path instead of erroring). If you already have a working rclone remote from another project, just copy that file here — no need to repeat the browser OAuth flow. Otherwise, configure one fresh:
   ```powershell
   rclone config --config docker\postgres\backup\rclone.conf config
   ```
3. Set `RCLONE_REMOTE` in `.env` to whatever you actually named the remote (see § 6).

### Running backups
```powershell
docker compose run --rm pg-backup
```
That's it — no flags needed for a plain backup. Trigger backups explicitly with the command above, or point a host-level scheduler (Windows Task Scheduler, systemd timer, etc.) at it for recurring backups.

### Listing and restoring
```powershell
docker compose run --rm --entrypoint sh pg-backup -c 'rclone lsf "$RCLONE_REMOTE:$RCLONE_BACKUP_FOLDER"'
docker compose run --rm pg-backup --restore --date=YYYY-MM-DD --yes
```
The restore target is the `--date=` flag. Restore pulls the file from Google Drive automatically if it isn't already present in `./backups`, and **replaces every database in the backup**. Omitting `--yes` prints a warning describing exactly what would be overwritten and exits without touching anything. Listing needs `--entrypoint sh` since the image's entrypoint is now fixed to `backup.sh`.

### What this deliberately does not cover
`ENCRYPTION_KEY` (decrypts stored Google Drive OAuth refresh tokens in the `user_drive_auth` table) is excluded from the automated backup on purpose — bundling a master key next to the data it decrypts is a needless blast-radius risk. Record it separately (e.g. a password manager). If it's ever missing or different after a restore, affected users simply need to reconnect their Google Drive — not a data-loss event, since their actual attachments remain safely in their own Drive regardless.

### Rotation
`backup.sh` deletes Drive backups older than `BACKUP_RETENTION_DAYS` (default 7) immediately after each successful upload — a failed upload never triggers rotation, and the newest backup can never prune itself. `scripts/cleanup-backups.ps1` separately handles local-disk `./backups` cleanup (also 7-day default) — unrelated to, and complementary with, the Drive-side rotation above.

---
## 10. Data Model Summary
Key entities:
- `User`
- `Category` (color, budgets)
- `Subcategory` (nested under Category)
- `Expense` (amount, date, category/subcategory, tags, attachment links)
- `Income`
- `Tag` (per-user tags for flexible filtering)
- `ImportSession'`

Notes: Recurring expenses are implemented by generating multiple expense rows at creation (no separate Recurrence entity). Budgeting fields exist, and UI/analytics are planned.

---
## 11. Reports & Analytics
Implemented:
- Yearly / Monthly Income vs Expense bar chart
- Click a month to drill-down into a subcategory pie chart
- Charts have an `aria-label`; anything clickable on a chart also has a button

---
## 12. Import & Export
CSV import pipeline exists with import session tracking. Deduplication logic has been implemented (`V2.2.0__expense_dedup.sql`). Export helpers produce CSV for selected time ranges.

---
## 13. Testing
```powershell
cd backend-rust; cargo test
cd ../mcp-server-rust; cargo test
cd ../frontend; npm test
```

The API tests need their own PostgreSQL server, see `backend-rust/README.md`.

---
## 14. Accessibility & UI
- UI uses Astryx components + custom Sass utilities in `frontend/src/styles/theme.scss`.
- ARIA attributes and keyboard focus handling for dialogs.

---
## 15. Performance & Notes
- Memoize table columns; TanStack Table recommended patterns are used
- The Expense table supports multi-column sorting (primary: amount desc, secondary: date desc) and server-side pagination to scale lists
- Charts resize with their container

---
## 16. Roadmap / Ideas
- Budget CRUD and variance insights
- Per-subcategory alerts (budget thresholds)
- Multi-currency support (future)
- Export charts as PDF/PNG

---
## 17. Contributing
1. Fork & clone
2. Make a branch: `git switch -c feature/...`
3. Run services, implement code & tests
4. Lint & format: `cargo clippy` and `cargo fmt` for Rust, `npm run lint` and `npm run format` in `frontend/`
5. Open PR and include screenshots for UI changes

---
## 18. License
See `LICENSE` in the repository root.

---
If you find issues, please open an Issue on GitHub. Enjoy!
