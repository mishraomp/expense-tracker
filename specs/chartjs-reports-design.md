# Reports on Chart.js

## Intent
Draw every report chart with Chart.js, using only its built-in chart types.

## Design
| Report | Chart |
|---|---|
| Spending over time | filled line; empty days, weeks, months between the first and last spending show as 0 |
| By category | doughnut |
| By subcategory | doughnut; HTML legend of buttons opens line items |
| Income vs expense | grouped bars; click a month, or pick it from buttons |
| Category budget | new: budget vs spent bars above the table |
| Subcategory budget | new: budget vs spent bars above the table |
| Category & tags | new: bars by subcategory above the table (not by tag: two-tag expenses would count twice) |

- Canvases get `role="img"` and a text label.
- Sizes come from classes in `theme.scss`, in rem. Only calculated chart heights and data colours are inline.
- Long bar charts scroll (monthly budgets give one row per month).
- Remove all `d3-*` packages and the unused `BudgetVsActualChart` and `CategoryTagBreakdownChart`.

## Non-goals
New report pages, backend changes, Chart.js plugins.

## Approaches
- `chart.js` + `react-chartjs-2` (picked): the wrapper handles create, update and destroy. One more small package.
- `chart.js` alone: one package fewer, but we write that wrapper ourselves.
