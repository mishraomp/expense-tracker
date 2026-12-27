# Budgets tab: design

Date: 2026-12-26

## Why

Budgets are squeezed into the Categories page, mixed with category names, colours and subcategories. Give them their own tab where you can set them and see spending against them.

## Goals

- A **Budgets** tab to set, change and clear **yearly, monthly and custom-range** budgets on categories and subcategories.
- Spent-versus-budget bars on the same screen.
- Categories page manages only names, colours, icons and subcategories.

## Non-goals

- No backend, database, OpenAPI or MCP changes.
- No change to Reports or the Expenses page.
- No "copy last year" button. 2027 budgets already exist.

## The screen

Route `/budgets`, with a link in the top navigation between Reports and Categories.

```
Budgets   [2026 v]   Spent $X of $Y
v Groceries                                                 [Add budget]
    Year 2026       [########--]  $spent / $budget          [Edit] [Clear]
    March 2026      [##########]  $spent / $budget  over $n [Edit] [Clear]
    > Non-identified              not set, spent $...       [Add budget]
> Vacation
    Jun 1 - Aug 15  [####------]  $spent / $budget          [Edit] [Clear]
> Transportation                  not set, spent $...       [Add budget]
```

- **Year picker:** 2025 to next year. Default is the current year. Every budget that overlaps the year is listed.
- **Categories** are listed with subcategories collapsed. A row can hold several budgets, each with its own dates and bar. Each bar counts spending within that budget's dates.
- **Form:** amount (zero or more, two decimals at most) and type: **Yearly** (the selected year), **Monthly** (pick a month) or **Custom** (start and end date).
- **Over budget:** shown with the word "over" and the amount, not colour alone.

## Totals

- Within a row, a budget that sits inside a longer one is not added again. A yearly budget plus a March budget counts as the yearly one. Twelve monthly budgets add up.
- A category's figure is the larger of its own total and the sum of its subcategories' totals (the same rule as today). When the sum wins, the row says "from subcategories".
- `$Y` is the sum of the category figures. `$X` is the year's spending in categories that have a figure.
- A budget that runs outside the selected year is listed with its dates but left out of `$Y`, with a short note.
- If two budgets in a row only partly overlap, both are added.

## Data

For year `Y`, the start is `Y-01-01` and the end is `Y-12-31`.

| Need | Existing request |
|---|---|
| Rows, including those with no budget | `GET /categories`, `GET /subcategories` |
| All budgets overlapping the year | `GET /reports/budgets/categories` and `/reports/budgets/subcategories`, with `startDate` and `endDate` |
| Spending | `GET /reports/spending-by-category` and `/spending-by-subcategory` |
| Save | `PUT /categories/{id}` or `PATCH /subcategories/{id}` with `budgetAmount` (as text), `budgetStartDate`, `budgetEndDate` |
| Clear | Same, with `budgetAmount: null` and both dates |

Rules:

- Spending is requested once per distinct budget date range, plus once for the selected year.
- From the budget reports, use only owner, amount and dates. Ignore `total_spent`. Remove repeated rows (same owner, start and end).
- Dates arrive as `YYYY-MM-DDT00:00:00.000Z`. Keep the first 10 characters; do not convert to local time.
- **Always send both dates**, on save and on clear. Clearing without dates deletes every period's budget for that row.
- **Changing dates:** save the new range, then clear the old one. Refuse the change if the row already has a budget with the new dates.
- **Custom dates must overlap the selected year.** The page loads only that year's budgets, so it could not see one it would overwrite.
- **Adding:** refuse dates that the row already has; edit that budget instead.
- For predefined categories, send only the budget fields.
- After a save or clear, refresh the category, subcategory and budget report queries.

## Known limits

- The spending requests count expenses of every status. The budget reports count only confirmed ones, so the two can differ.
- Subcategory spending counts split expense items. Its sum can differ from the category total.

## Removed from Categories

- Date filter, "Total budgeted" figure, and budget lines on rows (`CategoryList`).
- Budget fields in `CreateCategoryModal`, `EditCategoryModal` and `SubcategoryManager`.

## Code and tests

- New feature folder `frontend/src/features/budgets/`, route `frontend/src/routes/budgets.tsx`, link in `Layout.tsx`.
- Date-range, roll-up and total logic as plain functions with unit tests: monthly budget outside January, yearly plus monthly on one row, dates unchanged by time zone.
- Page tests: unset row, over budget, save sends both dates, clear sends both dates, a date change clears the old range.
- Update existing tests that expect budget fields on Categories.
- Styles in `theme.scss`, `rem`/`em` only. Bar width may be inline. Bars have accessible labels. Works on a phone.

## Approaches considered

1. **Frontend only (chosen).** Combines existing requests. No backend change. Costs extra spending requests when a year has many different date ranges (up to 12 months plus custom ranges).
2. **New backend summary.** One request returns the whole tree with spending. Fewer requests, but needs Rust, API tests and MCP updates.
3. **Budget report endpoints alone.** Rejected: they omit rows without a budget and count spending differently. The design uses them only to list budgets.

## Calls to check

- The tab replaces budget editing on Categories completely, so there is one place to edit.
- The totals rule above.

## Left to the builder

Component split, exact Bootstrap classes, and wording of empty and error states.
