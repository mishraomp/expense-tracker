# Bun Migration Assessment (Backend: NestJS/Express/Prisma → Bun)

**Status:** On hold — capability gaps found, not pursuing migration for now.
**Researched:** 2026-08-12
**Decision:** Documented here so this research doesn't need to be redone from scratch when revisited.

## Why this doc exists

We evaluated whether `backend/` (NestJS 11 + `@nestjs/platform-express` + Prisma 7 + Postgres) could
move from Node.js to the Bun runtime with matching capabilities. The research (10 parallel deep-dives,
each independently re-verified by a second adversarial pass) found real, currently-unresolved gaps in
areas core to this app. Given that, we're holding off rather than committing to a migration. This
snapshot captures what was found and what to re-check before revisiting.

**Caveat:** Bun's compatibility surface moves fast. Every claim below is dated (mostly GitHub issue
numbers/dates through Aug 2026) — re-verify against current Bun release notes and the linked issues
before acting on this later, don't just trust it as still-true.

## Bottom line

Not clean capability parity. Auth, crypto, and most export/import libs check out fine. But three things
that matter specifically for this app are open, unresolved risks as of this research:

1. **File uploads** (attachments + CSV/XLSX import via multer/busboy) — a core feature, with a live,
   disputed-but-data-backed multipart-truncation bug on stable Bun.
2. **Google Drive integration** (googleapis) — no confirmed production track record anywhere, plus a
   Windows-specific `fetch()` bug that matches this dev machine's exact Windows 11 build (26200).
3. **Container memory strategy** — `--max-old-space-size=150` (this repo's current OOM-prevention flag)
   is currently a silent no-op on Bun; no enforced heap cap exists yet. There's also no non-root
   distroless Bun image matching the current `distroless/nodejs26-debian13:nonroot` base.

## Capability matrix

| Area | Bun support | Notes |
|---|---|---|
| `jsonwebtoken` 9.0.2 + `jwks-rsa` 3.2.0 (Keycloak JWKS auth) | **Full** | Bun maintainers explicitly confirmed this exact version pair works ([oven-sh/bun#13682](https://github.com/oven-sh/bun/issues/13682), closed 2025-03-26). Don't upgrade `jwks-rsa` to 4.x without retesting ([#33180](https://github.com/oven-sh/bun/issues/33180), open). |
| `node:crypto` AES-256-GCM + `scryptSync` (refresh-token encryption) | **Full** | One narrow edge case (manual `OPENSSL_ia32cap` override on VAES CPUs, [#32124](https://github.com/oven-sh/bun/issues/32124)) doesn't apply to default config. |
| Prisma 7 + `@prisma/adapter-pg` — query execution | **Full at runtime** | Driver-adapter pattern is pure JS, no Rust binary — the strong story. |
| Prisma CLI (`prisma generate`) | **Partial** | Still shells out through Node even under `bunx`; needs Node ≥20.19/22.12/24 present in the build stage ([#28805](https://github.com/prisma/prisma/issues/28805), [#28784](https://github.com/prisma/prisma/issues/28784)). `prisma` is an optional peer dep and Bun installs optional peers by default → ~160MB image bloat unless `--omit=peer`. |
| Prisma long-running-process stability | **Concerning** | Prisma's own hosted platform (Prisma Compute) had to move off *stable* Bun onto an experimental canary build after hitting unbounded RSS growth and dead connection-pool bugs in long-lived services ([prisma.io/blog/bun-rust-rewrite-prisma-compute](https://www.prisma.io/blog/bun-rust-rewrite-prisma-compute), June 2026; [oven-sh/bun#29083](https://github.com/oven-sh/bun/issues/29083)). |
| `pg` 8.16.3 driver (TLS/SSL to Postgres) | **Partial** | Pure-JS, broadly compatible; historical TLS edge cases are now closed/fixed, but worth a smoke test if the Postgres endpoint requires TLS. |
| Export libs: `archiver` 7.0.1 | **Full** | Old stream/perf bugs fixed in Bun 1.1.7/1.2.10, nothing open. |
| Export libs: `adm-zip`, `csv-parser`, `json2csv` | **Partial** | Pure JS, no known breakage, but no direct positive confirmation either — inferred safe. `json2csv` is pinned to a `6.0.0-alpha.2` pre-release (independent risk). |
| Export libs: `xlsx` (SheetJS) 0.18.5 | **Partial** | Officially Bun-supported, but SheetJS docs say use `require()` not ESM `import`; one large-dataset `XLSX.write` memory-spike report was closed as "unreproduced," not confirmed fixed. |
| **File uploads** (multer 2.0.2 → busboy, via NestJS `FileInterceptor`) | **Partial — real risk** | Historical crash bugs are fixed, but multipart handling is still an active bug surface: an independent reporter's data shows current *stable* Bun still truncates ~20–40% of multipart uploads over 1MB; only Bun's canary channel has the fix ([#19097](https://github.com/oven-sh/bun/issues/19097) closure disputed). Also relevant: `#26638` "first multipart upload over HTTPS corrupts body" — fixed only on `main`, not in any shipped stable release as of this research. |
| **Google Drive integration** (`googleapis` v166 + `google-auth-library` + `gaxios`) | **Partial — real risk** | No corroborated production usage report found anywhere. `crypto.createSign` (RSA signing for JWT/service-account auth) reported ~20x slower than Node, no confirmed fix ([#9147](https://github.com/oven-sh/bun/issues/9147)). **`fetch()` returns `ConnectionRefused` for all `*.googleapis.com` hosts on Windows 11 build 26200** — closed by Bun maintainers as "not planned" ([#36104](https://github.com/oven-sh/bun/issues/36104)) — this matches the current dev machine's Windows build. |
| `@nestjs/schedule` cron jobs (`@Cron`/`@Interval`) | **Partial** | The job-scheduling code itself (wraps `cron` npm pkg) has no known bugs, but no direct production confirmation either. Bigger risk: a live, actively-discussed Bun issue about long-running containerized processes leaking memory/CPU until OOM-killed ([#17723](https://github.com/oven-sh/bun/issues/17723), still active) — directly relevant to a service that stays alive to run periodic jobs. |
| NestJS core / DI (decorators + `reflect-metadata`) | **Partial, unofficial** | Not certified as a runtime by NestJS. Package-manager-level Bun support just merged into `nest-cli` but only ships in the *unreleased* v12 pre-release (`next` npm tag), not stable. Decorator/transpiler bugs recur across Bun point releases but tend to get patched within days. |
| `@nestjs/swagger`, `class-validator`/`class-transformer` | **Unknown** | No positive or negative evidence found either way — untested gap. |
| Test tooling (vitest 4.0.14, `@vitest/coverage-v8`, supertest) | **No decision needed** | Tests can keep running via Node regardless of the production runtime decision — just don't pass `--bun`. Forcing Vitest onto Bun's own engine has open hangs ([#27002](https://github.com/oven-sh/bun/issues/27002)) and breaks `@vitest/coverage-v8` entirely (needs V8/`node:inspector`, which Bun doesn't implement). supertest+Express also has an open hang-on-exit bug under Bun ([#23648](https://github.com/oven-sh/bun/issues/23648)). |
| Docker: base images | **Full** | `oven/bun` publishes debian/slim/alpine/distroless variants, actively maintained (~40MB distroless). |
| Docker: non-root + distroless | **None** | No ready-made equivalent to `gcr.io/distroless/nodejs26-debian13:nonroot`. Bun's published distroless Dockerfile has no `USER` directive (runs as root). Workaround exists (`oven/bun:slim` + `USER bun`) but loses distroless hardening; a true custom non-root distroless build has documented glibc/permission pitfalls ([#4836](https://github.com/oven-sh/bun/issues/4836)). |
| Docker: memory cap (`--max-old-space-size` equivalent) | **None** | Currently a silent no-op on Bun ([#34917](https://github.com/oven-sh/bun/issues/34917), open; fix [PR #34924](https://github.com/oven-sh/bun/pull/34924), unmerged as of this research). Real benchmarks show OOM-kills under a tight cgroup limit where Node completes deterministically — directly threatens this repo's 150MB-capped container. |
| Docker: `bun install` from `package-lock.json` | **Full** | Auto-migrates to `bun.lock` on first install, non-destructive, mature. |
| Compiling TS→JS (`bun build`/`Bun.Transpiler` vs `nest build`/tsc) | **Don't use for this** | Keep `tsc`/`nest build` (or `nest build -b swc`) as the compiler; use Bun only to run the already-compiled `dist/main.js`. Bun's own bundler has recurring (if usually quickly-fixed) decorator-metadata emission bugs. |

## Revisit triggers

Worth re-running this assessment (or just re-checking these specific items) when:

- Bun ships an enforced heap-cap mechanism (track [oven-sh/bun#34924](https://github.com/oven-sh/bun/pull/34924)).
- The multipart-upload truncation fix reaches a stable Bun release, not just canary (track [oven-sh/bun#19097](https://github.com/oven-sh/bun/issues/19097) and [#26638](https://github.com/oven-sh/bun/issues/26638)).
- NestJS v12 ships stable with the merged Bun package-manager support ([nest-cli#3258](https://github.com/nestjs/nest-cli/pull/3258)), or NestJS publishes an official Bun runtime guide.
- Prisma Compute (Prisma's own hosted platform) moves back onto stable Bun rather than an experimental canary — a strong signal long-running-process stability has improved.
- The Windows `*.googleapis.com` `fetch()` bug ([#36104](https://github.com/oven-sh/bun/issues/36104)) gets reopened/fixed, if local dev on Windows matters.
- A credible, independently-corroborated production report of `googleapis`/`gaxios` running on Bun appears.

## Scope note

This assessment covered `backend/` only (the main NestJS API). `mcp-server/` (a separate small
Express-based MCP server) was not researched and would need its own pass if a Bun migration is
revisited — it has a much smaller/simpler dependency surface (Express 5, MCP SDK, no file uploads,
no Prisma, no Google integration) and is likely much lower-risk than the main backend.
