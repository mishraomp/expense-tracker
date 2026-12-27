# Astryx Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. The owner chose to run it without stopping.

**Goal:** Move the whole frontend to Astryx with the Matcha theme and new layouts.

**Architecture:** Wrap the app in the Astryx `Theme`. Put Bootstrap in a CSS layer below Astryx, convert screen by screen, then delete Bootstrap. Screen logic (hooks, services, handlers) stays; only markup and layout change.

**Tech Stack:** React 19, `@astryxdesign/core` 0.7.36, `@astryxdesign/theme-matcha` 0.7.36, TanStack Query/Router/Table, React Hook Form, Chart.js, Vitest.

**Spec:** [astryx-migration-design.md](astryx-migration-design.md)

## Global Constraints

- Exact versions: Astryx `0.7.36`. Do not run `astryx init`.
- Layer order: `reset, bootstrap, astryx-base, astryx-theme, app`.
- `mode="light"` until the last task, then `system`.
- No new features, no lost function, no summary cards. Backend untouched.
- `rem`/`em` only; no inline styles except dynamic values; SCSS for custom CSS.
- Every control keeps an accessible name. Keep existing visible labels and button text so role/label tests stay valid.
- Each task ends with `npm test`, `npm run build`, a browser check at desktop and phone width against a mock API (never real data), then a commit.

## Review Focus

- A dialog with a half-filled form: Escape or a backdrop click must not silently discard it (use `purpose="form"`).
- A selector or date field inside a dialog: its popup must be visible and clickable.
- An empty list and an API error on every converted screen.
- Long merchant descriptions and many tags on a phone width.
- A cleared number field: must not submit `NaN` or `0` as an amount.

## Shared pieces (Task 1 produces, all later tasks use)

- `components/ui/PageHeader.tsx`: `PageHeader({ title, description?, actions? })`
- `components/ui/AppDialog.tsx`: `AppDialog({ isOpen, onClose, title, width?, children })`
- `components/ui/RouterLink.tsx`: adapts TanStack `Link` to Astryx `as`/`href`
- `styles/index.css`: layer order and imports

## Tasks

- [ ] **1. Setup and clash test (Income).** `main.tsx`, `styles/`, `components/ui/`, `features/incomes/`, `tests/setup.ts` (dialog stubs). Test: `tests/unit/features/incomes/IncomesPage.spec.tsx`: lists rows, opens "Add New Income", delete asks to confirm. Layout: one header with "Add Income", a toolbar with year, month and the period total, then the table (cards on phone).
- [ ] **2. Frame.** `components/layout/Layout.tsx`, `AuthGuard`, `NotFound`, `SignInPage`, `routes/drive-callback.tsx`, `routes/oauth/callback.tsx`. Layout: side menu, drawer on phone, account at its foot.
- [ ] **3. Tags and Categories.** `TagList`, `TagsPage`, `CategoriesPage`, `CategoryList`, `SubcategoryManager`, category dialogs, `components/tags/*`, `SubcategorySelector`. Existing tag tests stay green.
- [ ] **4. Budgets and Reports.** `features/budgets/`, `features/reports/`. Reports split into tabs; chart colours read from theme tokens.
- [ ] **5. Import and attachments.** `features/import/`, `features/attachments/`.
- [ ] **6. Expenses.** `features/expenses/` table, filters, form, item editors. TanStack Table keeps sorting, paging and inline editing.
- [ ] **7. Clean-up.** Remove `bootstrap`, `bootswatch`, `scss/`, unused `theme.scss` rules and dead components; `mode="system"`; Astryx toasts in place of `react-toastify`; update `AGENTS.md`. Verify: `grep` finds no Bootstrap class, `npm test`, `npm run lint`, `npm run build`, every screen in light and dark.
