import { Button } from '@astryxdesign/core/Button';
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
        <span className="text-subtle">{unavailable ? 'unavailable' : 'loading'}</span>
      ) : (
        <>
          <div
            className="meter budget-line__bar"
            role="progressbar"
            aria-label={`${name} ${label}`}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percentUsed(spent, budget)}
          >
            <div
              className={`meter__fill ${over ? 'meter__fill--over' : ''}`}
              style={{ width: `${percentUsed(spent, budget)}%` }}
            />
          </div>
          <span>{`${formatMoney(spent)} / ${formatMoney(budget)}`}</span>
          {over && <span className="text-over">{`over ${formatMoney(spent - budget)}`}</span>}
        </>
      )}
      {note && <span className="text-subtle">{note}</span>}
      {onEdit && onClear && (
        <span className="budget-line__actions">
          <Button
            label={`Edit ${name} ${label}`}
            variant="ghost"
            size="sm"
            isDisabled={disabled}
            onClick={onEdit}
          >
            Edit
          </Button>
          <Button
            label={`Clear ${name} ${label}`}
            variant="ghost"
            size="sm"
            isDisabled={disabled}
            onClick={onClear}
          >
            Clear
          </Button>
        </span>
      )}
    </div>
  );
}
