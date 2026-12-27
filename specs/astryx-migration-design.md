# Move the frontend to Astryx (Matcha theme): design

Date: 2026-12-26
Status: approved 2026-12-26
Size: project

## Intent

The owner wants the app to look better. The chosen look is the Astryx **Matcha**
theme: warmer colours and rounder corners. Astryx is Meta's React design system
(https://astryx.atmeta.com/docs/getting-started). It replaces Bootswatch Zephyr
and Bootstrap.

The owner also wants the screens **rearranged**, not only restyled: the whole
app gets a new layout as well as a new look.

## Goals

- Every screen uses Astryx components and the Matcha theme.
- Every screen, and the frame around them, gets a new layout.
- Bootstrap, Bootswatch and Bootstrap class names are gone at the end.
- The app works after every step, and the owner can check each screen.

## Non-goals

- No new features and no changes to what a screen does. A new layout moves and
  groups the information and controls that are already there.
- No summary cards on the Expenses screen (the preview showed them; the owner
  declined).
- No change to the backend, the MCP server or the API.
- No new chart library.

## Anti-goals

- A screen loses a function (inline editing, sorting, filtering, attachments,
  import) to get the new look.
- Two styling systems remain for good.

## Approaches

| Approach | Good | Cost |
|----------|------|------|
| **Screen by screen (chosen)** | App keeps working; each screen is checked alone | Mixed look for a while; styles can clash |
| All at once on a branch | No mixed look, nothing temporary | One very large review; blocks other frontend work |
| Repaint Bootstrap in Matcha colours | Little work and risk | Not Astryx; only resembles the preview |

The owner chose screen by screen: 60 or more files is too much to check at once,
and Astryx is pre-1.0, so problems should show early.

## Constraints

- The Budgets tab and report chart work is committed (`0b683c8`). The migration
  is built on branch `feat/astryx`.
- React 19 (in place). Astryx is MIT licensed.
- Astryx is at 0.7.36 and has breaking changes between releases. Pin exact
  versions. Upgrade only as a separate change.
- `@astryxdesign/charts` on npm is only a placeholder marked "Do not install".
- Project rules still apply: `rem`/`em` only, no inline styles except dynamic
  values, responsive, WCAG AA contrast, modals trap focus and close on Escape.

## Order of work

No mock-ups: the builder chooses each new layout and builds it, and the owner
asks for changes afterwards. Step 1 also settles the layout of the frame, so
that later screens fit it.

Each step ends with tests, lint, build and a look in the browser at phone,
tablet and desktop width. Work continues to the next step without waiting.

1. **Setup and clash test on the Income screen.** Add Astryx, the theme and the
   style layers. Convert the Income screen (page, table, form dialog). Then check
   that the unconverted screens look as before and that Income has the stock
   Matcha look (colours, fonts, corners, spacing) that the owner saw in a
   throwaway preview. The preview is not part of the repository.
   Stop only if the
   clash cannot be fixed with style layers; then return to the choice of
   approach.
2. **Frame:** main menu, mobile menu, account dialog, sign-in, not-found and
   OAuth callback screens.
3. **Tags**, then **Categories** (with subcategories).
4. **Budgets**, then **Reports** (charts recoloured here).
5. **Import** and the **attachment** dialogs.
6. **Expenses** last: table, filters and expense form. It is the largest and
   benefits from the patterns settled before it.
7. **Clean-up:** remove Bootstrap, Bootswatch and the old styles; turn on
   light/dark; replace the toast library; update the project rules.

Shared pieces (tag selectors, tag badge, subcategory selector) move with the
first screen that needs them. If an unconverted screen also uses one, it gets the
new look there too; check that screen.

## Decisions

The owner decided the theme (Matcha), no summary cards, screen by screen with a
clash test first, and new layouts across the app. The rest below are proposals
made for the owner.

### Styles
- Use Astryx's prebuilt CSS. No StyleX build plugin.
- Declare one layer order: `reset, bootstrap, astryx-base, astryx-theme, app`.
  Bootstrap CSS goes in the `bootstrap` layer, so it cannot override Astryx.
- Layout uses Astryx layout components. Remaining custom CSS stays in CSS/SCSS
  files. No Tailwind.
- Load the Matcha fonts from the theme package.

### Light and dark
- Stay **light** during the migration, because Bootstrap screens have no dark
  style. Follow the computer's setting from step 7.

### Components
- Forms keep React Hook Form. Astryx inputs give a value, not an event, so
  fields use `Controller`.
- The expenses table keeps TanStack Table for sorting, paging and inline
  editing. Only the markup changes to Astryx table parts.
- Modals become Astryx dialogs.
- Charts stay on Chart.js and take their colours from the theme.
- Keep the `bootstrap-icons` icon font. It works without Bootstrap.
- Toasts: keep `react-toastify` until step 7, then use Astryx toasts.

### Tooling
- Do not run `astryx init` without asking. It writes to `AGENTS.md`.

## Risks

- **Style clash.** Bootstrap styles plain elements (headings, buttons, body).
  Astryx themes some of these in its lowest layer. Step 1 tests this.
  Bootstrap's `!important` utility classes still win where they are used, so a
  converted screen must have none left.
- **Contrast.** Check Matcha's muted text for WCAG AA in light and dark.
- **Tests.** Astryx dialogs and selectors may need browser features that the
  test environment (jsdom) lacks. Tests that find elements by class will break;
  change them to find by role or label.
- **Missing parts.** If Astryx has no good match for a control, keep the current
  behaviour in a small custom component with theme colours, and tell the owner.

## Done when

- No `bootstrap` or `bootswatch` package, import or class name remains.
- Every screen works in light and dark at phone, tablet and desktop width.
- `npm test`, `npm run lint` and `npm run build` pass.
- `AGENTS.md` says to use Astryx components and tokens, not Bootstrap classes.

## Left to the builder

Component choice for each control, file layout for styles, and how to split each
step into commits.
