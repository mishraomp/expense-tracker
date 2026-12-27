# Expense Tracker - AI Agent Guidelines

This document provides guidelines for AI agents working on the Expense Tracker project.

---

## Project Overview

Full-stack personal finance application with:
- **Backend**: Rust (axum + sqlx) in `backend-rust/`, PostgreSQL 19
- **MCP server**: Rust in `mcp-server-rust/`
- **Frontend**: React 19 + TypeScript + TanStack (Query/Router/Table) + Astryx design system (Matcha theme) + Sass
- **Auth**: Password sign-in with a session cookie, in `backend-rust/src/auth.rs`
- **Testing**: `cargo test` for Rust, Vitest for the frontend
- **Documentation**: Markdown files and inline code comments
- **Dependency Management**: Cargo and npm, with latest stable versions of dependencies

---

## Technology Stack

### Backend (`backend-rust/`)
| Technology | Purpose |
|------------|---------|
| axum | HTTP API |
| sqlx | Database access |
| PostgreSQL 19 | Primary database |
| Flyway | Migrations |

### Frontend (`frontend/`)
| Technology | Version | Purpose |
|------------|---------|---------|
| React | 19.x | UI framework |
| TypeScript | 6.0.x | Type safety |
| TanStack Query | 5.x | Data fetching and caching |
| TanStack Router | 1.x | Type-safe routing |
| TanStack Table | 9.x | Data tables |
| Astryx (`@astryxdesign/core`, `theme-matcha`) | 0.7.36 (exact) | Components and theme |
| Bootstrap Icons | 1.x | Icon font |
| Sass | - | CSS preprocessing |
| Chart.js | 4.x | Data visualization (with react-chartjs-2) |
| Vitest | 5.x | Unit tests |

### Infrastructure
| Technology | Purpose |
|------------|---------|
| Docker Compose (Podman) | Service orchestration |

---

## Code Style Guidelines

### TypeScript/JavaScript
- Use TypeScript strict mode
- Prefer `const` over `let`, avoid `var`
- Use async/await over raw Promises
- Export types/interfaces separately from implementations
- Always use 2 space for indentation
- Use CamelCase for naming
- 


### CSS/Styling - CRITICAL RULES
1. **Use `rem` or `em` units ONLY** - Never use `px` values
2. **All custom CSS must be in CSS/SCSS files** - No inline styles in components
3. **Prefer Astryx components** (`@astryxdesign/core/<Name>`) over custom CSS. Shared wrappers are in `frontend/src/components/ui/`. Colours come from theme tokens (`--color-*`), so light and dark both work
4. **Must be responsive** for all screen sizes - test at mobile, tablet, and desktop breakpoints

CSS utilities are centralized in `frontend/src/styles/theme.scss`. Add new utility classes there instead of using inline styles.

**Exception**: Dynamic values that come from the database (e.g., user-defined colors) or calculated values (e.g., progress bar widths) may use inline styles.

### Backend Conventions
- One file per feature under `backend-rust/src/modules/`
- Check requests with the helpers in `src/validate.rs`; reply with errors from `src/error.rs`
- Write SQL with bound parameters, never string formatting of input
- Update `backend-rust/openapi.json` when a route changes; the MCP server builds its tools from it
- Run `cargo fmt` and `cargo clippy --all-targets`

### Frontend Conventions
- Feature-based folder structure under `src/features/`
- Shared components in `src/components/`
- API calls through services in `src/services/`
- State management with Zustand stores in `src/stores/`
- Forms using React Hook Form
- **UI changes are not done until the backend serves them.** At the end of any story or task that changes the UI, build the frontend, serve that build from the backend, and check it loads there. The Vite dev server doesn't count

---

## Project Structure

```
expense-tracker/
├── backend-rust/
│   ├── src/              # main, auth, http, modules/
│   ├── tests/            # API tests
│   ├── migrations/       # Flyway SQL migrations (V*.sql)
│   └── openapi.json
├── mcp-server-rust/      # MCP server
├── frontend/
│   ├── src/              # components, features, services, stores, styles, types
│   └── tests/            # unit and e2e tests
├── docker/postgres/      # Database init and backup job
├── specs/                # Feature specifications and ADRs
└── load-tests/           # k6 performance tests
```

---

## Key Files

| File | Purpose |
|------|---------|
| `backend-rust/migrations/` | Database schema |
| `backend-rust/openapi.json` | API description |
| `frontend/src/styles/theme.scss` | Global CSS utilities and theme |
| `compose.yml` | Service definitions |
| `.github/agents/` | Speckit agents for automated workflows |

---

## Commands Reference

### Backend and MCP server
```powershell
cd backend-rust      # or mcp-server-rust
cargo run
cargo test           # backend tests need a test database, see backend-rust/README.md
cargo clippy --all-targets
cargo fmt
```

### Frontend
```powershell
cd frontend
npm install          # Install dependencies
npm run dev          # Start dev server; sends /api to the Rust API on port 3000
npm test             # Run all tests
npm run test:cov     # Run tests with coverage
npm run lint         # Lint and fix
npm run format       # Format code with Prettier
npm run build        # Production build
```

### Services
```powershell
podman compose up -d postgres flyway api mcp-server
podman compose logs -f api
podman compose down
```

---

## Testing Guidelines

### Backend Tests
- API tests are in `backend-rust/tests/`; they need a PostgreSQL server that is only for tests
- Google Drive is replaced by a mock server

### Frontend Tests
- Place unit tests in `frontend/tests/unit/`
- Use Testing Library conventions (`@testing-library/react`)
- Test user interactions and accessibility
- Prefer `getByRole`, `getByLabelText` over `getByTestId`

### Running Tests
```powershell
# Backend
cd backend-rust; cargo test

# Frontend
cd frontend; npm test
```

---

## Git Workflow

1. Create feature branch from `main`: `git switch -c feature/<name>`
2. Make changes following code style guidelines
3. Run tests and linting before committing
4. Use conventional commit messages:
   - `feat:` for new features
   - `fix:` for bug fixes
   - `refactor:` for code refactoring
   - `docs:` for documentation
   - `test:` for test changes
   - `style:` for formatting/styling
   - `chore:` for maintenance tasks
5. Create PR with description
6. Merge to `main` after review

---

## Expense Data Rules

### ⚠️ CRITICAL RULE: No expense without full classification

Every expense that you create, import, or edit **MUST** have all of these:

1. **Category** - matches what was bought
2. **Subcategory** - belongs to that category. A placeholder such as `Non-identified` does not count
3. **Description** - the merchant and what was bought. Never blank
4. **Tags** - at least one

If you cannot tell what any of these should be, **ask the user before you save**. Do not guess, and do not leave a field empty "to fix later".

- Look up the existing categories, subcategories, and tags first, and reuse them. Ask before you create a new one.
- The API and the database (`V3.4.0__require_expense_classification.sql`) enforce a subcategory, a description, and a tag. Neither rejects `Non-identified`, so check that yourself.
- Expenses that predate the rule may still be incomplete. Editing one in the app means filling the gaps; deleting it still works.
- A subcategory in use, or the only tag on an expense, cannot be deleted.
- Any code that writes expenses must write their tags in the **same transaction**.
- Tools: `expenses_create` and `expenses_update` take `tagIds`; `expenses_bulk_create` takes `tagNames` and `subcategoryName`. An `add_expense` from an older desktop extension build sends no tags and is rejected.
- `expenses_create` adds GST/PST **on top of** `amount`. If the amount already includes tax (a card or receipt total), leave `gstApplicable` and `pstApplicable` unset.
- The rule also applies to recurring and imported entries.
- Do not bulk-edit old expenses to meet this rule unless the user asks.

---

## Database Migrations

1. Add `backend-rust/migrations/V<version>__<snake_case_name>.sql` (Flyway naming).
2. Run `podman compose up -d flyway` and check `podman logs expense-tracker-flyway`.
3. Run `cargo test` in `backend-rust/`.

- Never edit a migration that has run; add a new one.
- One logical change per file, with its indexes and CHECK constraints.

---

## Environment Variables

### Backend (`backend-rust/.env`)
- `POSTGRES_HOST`, `POSTGRES_PORT`, `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DATABASE` - database
- `COOKIE_SECURE` - `true` limits the session cookie to HTTPS
- `MCP_LOCAL_BYPASS_SECRET`, `MCP_LOCAL_BYPASS_USER_EMAIL` - local access for the MCP server
- `PORT` - Server port

### Frontend (Vite)
- `VITE_API_URL` - API address, `/api/v1` by default

---

## Accessibility Requirements

- All form inputs must have labels
- Interactive elements must have ARIA attributes
- Charts must have an `aria-label`; anything clickable on a chart also needs a button
- Modals must trap focus and handle escape key
- Color contrast must meet WCAG AA standards

---

## Performance Considerations

- Memoize table column definitions (TanStack Table)
- Use React Query for data caching
- Charts fill a `.chart-box` parent (`maintainAspectRatio: false`)
- Consider virtualization for large lists

---

## Common Patterns

### Adding a New Backend Endpoint
1. Add the handler and its route in `backend-rust/src/modules/<feature>.rs`
2. Add a test in `backend-rust/tests/api/`
3. Update `backend-rust/openapi.json` and the MCP tool fixtures

### Adding a New Frontend Feature
1. Create feature folder under `src/features/<feature>/`
2. Add API service in `src/services/`
3. Add types in `src/types/` or feature folder
4. Create components in feature folder
5. Add route in `src/routes/`
6. Add unit tests in `tests/unit/`

### Adding a New CSS Utility
1. Add class to `frontend/src/styles/theme.scss`
2. Use rem/em units (1rem = 16px base)
3. Follow existing naming conventions
4. Consider responsive breakpoints

---

## Troubleshooting

### Port Conflicts
- API and web app: 3000
- Frontend dev server: 5173
- PostgreSQL: 5432
- MCP server: 3400

### Docker Issues
```powershell
podman compose down
podman compose up -d postgres flyway api mcp-server
```

---

## Additional Resources

- Feature specifications: `specs/` directory
- ADRs (Architecture Decision Records): `specs/*/adr-*.md`
- Agent configurations: `.github/agents/`
- Load test documentation: `load-tests/README.md`
