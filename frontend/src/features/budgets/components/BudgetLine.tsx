import { formatMoney } from '../lib/rollup';

export interface BudgetLineProps {
  /** Owner name, used in the name of the bar. */
  name: string;
  label: string;
  /** Cents. */
  budget: number;
  /** Cents. `undefined` when there is no figure to show. */
  spent: number | undefined;
  /** Says why there is no figure: a failed request, not loading. */
  unavailable?: boolean;
  note?: string;
  /** Lines that are not a stored budget have no actions. */
  onEdit?: () => void;
  onClear?: () => void;
  disabled?: boolean;
}

const percentUsed = (spent: number, budget: number) => {
  if (budget <= 0) return spent > budget ? 100 : 0;
  return Math.min(100, Math.max(0, Math.round((spent / budget) * 100)));
};

export function BudgetLine({
  name,
  label,
  budget,
  spent,
  unavailable,
  note,
  onEdit,
  onClear,
  disabled,
}: BudgetLineProps) {
  const over = spent !== undefined && spent > budget;
  return (
    <div className="budget-line">
      <span className="budget-line__label">{label}</span>
      {spent === undefined ? (
        <span className="text-muted">{unavailable ? 'unavailable' : 'loading'}</span>
      ) : (
        <>
          <div
            className="progress budget-line__bar"
            role="progressbar"
            aria-label={`${name} ${label}`}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percentUsed(spent, budget)}
          >
            <div
              className={`progress-bar ${over ? 'bg-danger' : ''}`}
              style={{ width: `${percentUsed(spent, budget)}%` }}
            />
          </div>
          <span>{`${formatMoney(spent)} / ${formatMoney(budget)}`}</span>
          {over && (
            <span className="text-danger fw-semibold">{`over ${formatMoney(spent - budget)}`}</span>
          )}
        </>
      )}
      {note && <span className="text-muted small">{note}</span>}
      {onEdit && onClear && (
        <span className="d-flex gap-1 ms-auto">
          <button
            type="button"
            className="btn btn-outline-secondary btn-sm"
            aria-label={`Edit ${name} ${label}`}
            disabled={disabled}
            onClick={onEdit}
          >
            Edit
          </button>
          <button
            type="button"
            className="btn btn-outline-danger btn-sm"
            aria-label={`Clear ${name} ${label}`}
            disabled={disabled}
            onClick={onClear}
          >
            Clear
          </button>
        </span>
      )}
    </div>
  );
}
