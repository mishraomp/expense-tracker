# PGlite Migration Assessment (electric-sql/pglite)

**Status:** Not viable — architectural mismatch, not pursuing.
**Researched:** 2026-08-12
**Decision:** Documented here so this research doesn't need to be redone from scratch.

## Why this doc exists

We evaluated whether the current standalone `postgres:18` server could be replaced with
[PGlite](https://github.com/electric-sql/pglite) (an embedded, WASM-compiled Postgres). Unlike the
[Bun migration assessment](bun-migration-assessment.md), this isn't a set of "validate before trusting"
gaps — it's a fundamental architectural mismatch between what PGlite is and what this app's Postgres
server currently does. 7 research areas, with adversarial re-verification on the 4 highest-stakes claims
(mostly `confirmed`, one `partially_confirmed` with a minor correction, no `refuted`).

**Caveat:** PGlite is a fast-moving young project (still "Alpha"-badged, pre-1.0). Re-verify against
current docs/issues before revisiting — don't just trust this snapshot as still-true.

## Current setup being evaluated for replacement

One `postgres:18` Docker container hosts **three separate logical databases**:
- `expense_tracker` — this app's own data, accessed by NestJS via `@prisma/adapter-pg`
- `keycloak` — used directly by a separate Keycloak 26.7 Java/JDBC container for auth
- `metabase` — used directly by a separate Metabase v0.56 BI container over JDBC for reporting

Schema is owned by **Flyway** SQL migrations (JDBC), not Prisma Migrate. The schema uses `uuid-ossp` and
`pg_trgm` extensions, several PL/pgSQL trigger functions, and — the most demanding piece — a
materialized view (`mv_expense_list`, with GIN indexes on a tsvector column, a trigram-indexed text
column, and a `uuid[]` array column) kept in sync via `REFRESH MATERIALIZED VIEW CONCURRENTLY` fired
from `AFTER` triggers on 7 tables. Backups are plain `pg_dump`-produced `.sql.gz` files.

## Bottom line

PGlite 0.5.4 (current as of this research) is a genuine PostgreSQL 18.3 build with excellent raw SQL
feature parity — every individual capability this schema needs passed direct empirical testing. **The
problem is architectural, not a missing SQL feature:**

1. **PGlite is single-connection by design** (WASM/Emscripten can't `fork()` — confirmed in the shipped
   source code via an `async-mutex`-gated query/transaction queue, not just doc wording). A live NestJS
   API serving concurrent HTTP requests would have every DB call serialize behind that mutex.
2. **`REFRESH MATERIALIZED VIEW CONCURRENTLY` runs, but its entire purpose can't be realized** — there's
   no second session for it to avoid blocking, since PGlite has no real concurrent backends. This app
   fires that refresh from triggers on nearly every write.
3. **It can't reproduce the 3-database topology.** A PGlite instance is one database, with no built-in
   network listener. Keycloak and Metabase would need something else entirely; Flyway has no supported
   path to PGlite at all.
4. **This is explicitly outside PGlite's own stated scope.** ElectricSQL positions it for local-first
   apps, browser embedding, CI/testing, and local dev — never as a production server behind concurrent
   traffic. It's still "Alpha"-badged at v0.5.4.

## Capability matrix

| Area | PGlite support | Notes |
|---|---|---|
| Postgres version parity | **Full** | PGlite 0.5.4 = genuine PostgreSQL 18.3 (verified via `SELECT version()`). Matches this app's `postgres:18` target. Historically lags real Postgres by ~7-9 months per major version. |
| `uuid-ossp`, `pg_trgm` extensions | **Full** | Both bundled and empirically verified working (including a GIN trigram index). |
| `CREATE MATERIALIZED VIEW` / plain `REFRESH` | **Full** | Verified end-to-end (stale→refreshed). |
| `REFRESH MATERIALIZED VIEW CONCURRENTLY` | **Partial — hollow** | Statement executes without SQL error, but the actual concurrency guarantee cannot be exercised — PGlite has no second connection to benefit from it. A sibling command, `CREATE INDEX CONCURRENTLY`, was outright broken until March 2026 (v0.4.0) — real precedent for fragility in this command family. |
| GIN indexes (trigram/tsvector/`uuid[]`), full-text search | **Full** | All three index shapes this schema uses, empirically verified. |
| PL/pgSQL functions, row-level BEFORE / statement-level AFTER triggers | **Full** | Verified a statement-level trigger fires exactly once per multi-row INSERT (not once per row) — matches this schema's pattern. |
| **Concurrent query/transaction execution** | **None** | Confirmed in shipped source: every query/transaction is gated by `#queryMutex`/`#transactionMutex` (`async-mutex`). No real parallel execution — concurrent HTTP requests serialize. Current open issues show the "multiplexer" workaround can **permanently deadlock** (#1046) or **SIGSEGV** (#1053) under realistic concurrent use. |
| Connection-pool equivalent | **None** | No pool in core PGlite — one instance is architecturally one session. `@prisma/adapter-pg`'s underlying `pg` driver is built around pooling multiple backends, which doesn't exist here. |
| Wire-protocol exposure for external JDBC tools (`pglite-socket`) | **Partial, immature** | Official but young (v0.2.7). **No SSL/TLS support at all.** Concrete JDBC compatibility bugs (unparseable `server_version` breaking strict clients; server-side prepared statements — what JDBC relies on — have an open unresolved bug). Docs themselves say "not all use cases are guaranteed to work." |
| Hosting 3 independent logical databases in one instance | **None** | A PGlite instance is bound to exactly one database at construction. No multi-database-per-instance story exists (open feature request since Sept 2024, unresolved). Would need 3 separate PGlite processes/ports — a fundamentally different, heavier topology. |
| Keycloak / Metabase running against PGlite | **None** | No evidence anywhere of either tool ever being run against PGlite, in production or otherwise. Both use pooled JDBC connections — the exact scenario PGlite's architecture is weakest against. |
| Flyway migrations against PGlite | **None** | No supported path. Every wire-protocol bridge is experimental; one (`pg-gateway`) has an open bug specifically about Prisma+PGlite prepared-statement failures, a strong signal Flyway's heavy JDBC `PreparedStatement` use would hit the same wall. |
| Official Prisma driver adapter | **None** | Tracking issue open since April 2024, no roadmap. A community adapter exists but migration-lifecycle support (`migrate dev`/`deploy`) is still "planned," not shipped — and Prisma 7 now *requires* a driver adapter for every database, making this unofficial package load-bearing if adopted. |
| Extension activation model | **Incompatible with current provisioning** | PGlite extensions are registered via a JS constructor option at process startup, not plain `CREATE EXTENSION` SQL — incompatible with how Flyway currently provisions `uuid-ossp`/`pg_trgm`. |
| Durability (WAL/fsync) for server-side (NodeFS) persistence | **None documented** | No documented crash-recovery story comparable to real Postgres. An **unmerged, open PR (#892)** shows the current shipped release has **zero protection against two processes writing the same data directory** — a real risk during rolling deploys/restarts, not theoretical. |
| Backup/restore compatibility with existing `pg_dump .sql.gz` workflow | **Partial, requires re-tooling** | Standard `pg_dump`/`pg_restore` can't connect to PGlite directly (no network listener by default). Would require the immature `pglite-socket` bridge; PGlite's own bundled dump tools aren't drop-in replacements for the current pipeline. |
| Horizontal scaling (multiple API replicas) | **None** | No multi-instance/replication story exists or is imminent — deferred to an unshipped roadmap item. Running N replicas would mean N uncoordinated database copies, not shared access. |
| Official Docker deployment guidance for server use | **None** | Docker in the official project is a *build*-time dependency (compiling the WASM engine), not a runtime/deployment story. Only unofficial community wrappers exist. |
| Overall maturity / scope fit | **Mismatch** | Still "Alpha"-badged at v0.5.4 (pre-1.0). ElectricSQL's own stated use cases: local-first apps, browser embedding, unit/CI testing, local dev, edge AI/RAG — never a production OLTP server behind concurrent traffic. No case study anywhere of PGlite as the sole production datastore for a live multi-user API. |

## What would have to be true for this to work

None of this is "wait for a specific fix" the way the Bun blockers were — it would require PGlite to
ship genuine multi-process/multi-connection support (tracked only as an unmerged draft PR, no ETA),
plus a mature, SSL-capable, multi-database wire-protocol server, plus a documented production
deployment/durability story, plus someone else already proving Keycloak/Metabase work against it. That's
a different, far larger project than PGlite is today or has ever positioned itself to become.

## Notable context

On/around this research date, Databricks announced acquiring Electric (ElectricSQL), with the team
joining Neon. This is a business/team consolidation, not a technical roadmap commitment — it doesn't
change any finding above, but it means PGlite's ownership is in transition, which if anything makes any
near-term resolution of the multi-connection gap less predictable, not more.
