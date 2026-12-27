# Expense Tracker Frontend

A React + TypeScript + Vite application for personal expense tracking.

## Quick Start

```bash
npm install
npm run dev
```

## Scripts

| Script | Description |
|--------|-------------|
| `npm run dev` | Start development server |
| `npm run build` | Production build |
| `npm run lint` | Lint and fix |
| `npm run format` | Format with Prettier |
| `npm test` | Run unit tests |
| `npm run test:cov` | Unit tests with coverage |

---

## End-to-End (E2E) Testing

E2E tests use [Playwright](https://playwright.dev/) and live in `frontend/e2e/`.

> **Do not run these tests against your own data.** They create and delete expenses, and add an `e2e` tag and an `E2E Subcategory` for the signed-in user. Use a throwaway database and a test user.

### Prerequisites

All commands are for PowerShell, from the project root unless noted.

1. **Start a throwaway database** and apply the schema:
   ```powershell
   podman run -d --rm --name expense-e2e-db -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=expense_e2e -p 127.0.0.1:55433:5432 postgres:19
   Start-Sleep 10
   podman exec expense-e2e-db psql -U postgres -d expense_e2e -c 'CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\"'
   podman run --rm --network container:expense-e2e-db -v "${PWD}/backend-rust/migrations:/flyway/sql:ro" flyway/flyway:13.15-alpine "-url=jdbc:postgresql://localhost:5432/expense_e2e" "-user=postgres" "-password=postgres" migrate
   ```
2. **Build the web app and the API:**
   ```powershell
   npm --prefix frontend run build
   cargo build --manifest-path backend-rust/Cargo.toml
   ```
3. **In a second terminal, set up and start a test API.** It runs from the temp folder on purpose: the program reads `.env` from the current folder or its parents, and yours could point it at your real database.
   ```powershell
   $repo = $PWD.Path
   $env:POSTGRES_HOST = "127.0.0.1"; $env:POSTGRES_PORT = "55433"; $env:POSTGRES_USER = "postgres"
   $env:POSTGRES_PASSWORD = "postgres"; $env:POSTGRES_DATABASE = "expense_e2e"
   $env:NODE_ENV = "production"; $env:PORT = "3199"; $env:FRONTEND_PATH = "$repo/frontend/dist"
   Remove-Item Env:PGBOUNCER_URL -ErrorAction SilentlyContinue
   Set-Location $env:TEMP
   "e2e-local-password-123" | & "$repo/backend-rust/target/debug/expense-tracker-api.exe" create-user e2e@example.com
   & "$repo/backend-rust/target/debug/expense-tracker-api.exe"
   ```

When you are done, stop the API with Ctrl+C and remove the database with `podman stop expense-e2e-db`.

### Install Browsers

```bash
npm run e2e:install
```

### Run Tests

```bash
# Headless (default)
npm run e2e:run

# Headed (see browser)
npm run e2e:run:headed

# CI mode (list reporter)
npm run e2e:ci
```

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `E2E_BASE_URL` | `http://localhost:3000` | App under test. Set it to `http://localhost:3199` for the test API above |
| `E2E_USERNAME` | none | Email of the test user (`create-user` in `backend-rust/README.md`) |
| `E2E_PASSWORD` | none | Password of the test user |

Example (PowerShell):
```powershell
$env:E2E_BASE_URL = "http://localhost:3199"
$env:E2E_USERNAME = "e2e@example.com"
$env:E2E_PASSWORD = "e2e-local-password-123"
npm --prefix frontend run e2e:run
```

### Test Structure

```
frontend/e2e/
├── playwright.config.ts    # Playwright configuration
└── tests/
    ├── helpers/
    │   ├── auth.ts         # Login helper
    │   └── fixtures.ts     # Test data helpers (CRUD)
    ├── login.spec.ts       # P1: Login & navigation
    ├── crud.spec.ts        # P2: Expense CRUD
    ├── attachments.spec.ts # P3: Choosing files (a real upload needs Google Drive)
    └── layout.spec.ts      # No sideways scroll, dark mode switch (desktop and phone)
```

### Artifacts

On failure, Playwright captures:
- **Screenshots** — `test-results/`
- **Traces** — viewable with `npx playwright show-trace <trace.zip>`
- **HTML Report** — `playwright-report/index.html`

Open the HTML report:
```bash
npx playwright show-report playwright-report
```

### CI Integration

E2E tests run automatically on PRs to `main`/`release` via `.github/workflows/e2e.yml`.

Set repository secrets `E2E_USERNAME` and `E2E_PASSWORD` (or rely on defaults).

---

## React + TypeScript + Vite

This template provides a minimal setup to get React working in Vite with HMR and some ESLint rules.

Currently, two official plugins are available:

- [@vitejs/plugin-react](https://github.com/vitejs/vite-plugin-react/blob/main/packages/plugin-react) uses [Babel](https://babeljs.io/) (or [oxc](https://oxc.rs) when used in [rolldown-vite](https://vite.dev/guide/rolldown)) for Fast Refresh
- [@vitejs/plugin-react-swc](https://github.com/vitejs/vite-plugin-react/blob/main/packages/plugin-react-swc) uses [SWC](https://swc.rs/) for Fast Refresh

## React Compiler

The React Compiler is not enabled on this template because of its impact on dev & build performances. To add it, see [this documentation](https://react.dev/learn/react-compiler/installation).

## Expanding the ESLint configuration

If you are developing a production application, we recommend updating the configuration to enable type-aware lint rules:

```js
export default defineConfig([
  globalIgnores(['dist']),
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      // Other configs...

      // Remove tseslint.configs.recommended and replace with this
      tseslint.configs.recommendedTypeChecked,
      // Alternatively, use this for stricter rules
      tseslint.configs.strictTypeChecked,
      // Optionally, add this for stylistic rules
      tseslint.configs.stylisticTypeChecked,

      // Other configs...
    ],
    languageOptions: {
      parserOptions: {
        project: ['./tsconfig.node.json', './tsconfig.app.json'],
        tsconfigRootDir: import.meta.dirname,
      },
      // other options...
    },
  },
]);
```

You can also install [eslint-plugin-react-x](https://github.com/Rel1cx/eslint-react/tree/main/packages/plugins/eslint-plugin-react-x) and [eslint-plugin-react-dom](https://github.com/Rel1cx/eslint-react/tree/main/packages/plugins/eslint-plugin-react-dom) for React-specific lint rules:

```js
// eslint.config.js
import reactX from 'eslint-plugin-react-x';
import reactDom from 'eslint-plugin-react-dom';

export default defineConfig([
  globalIgnores(['dist']),
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      // Other configs...
      // Enable lint rules for React
      reactX.configs['recommended-typescript'],
      // Enable lint rules for React DOM
      reactDom.configs.recommended,
    ],
    languageOptions: {
      parserOptions: {
        project: ['./tsconfig.node.json', './tsconfig.app.json'],
        tsconfigRootDir: import.meta.dirname,
      },
      // other options...
    },
  },
]);
```
