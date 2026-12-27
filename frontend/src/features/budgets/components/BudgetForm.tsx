import { useId, useState } from 'react';
import { useForm, useWatch } from 'react-hook-form';
import {
  monthRange,
  MONTHS,
  periodOf,
  sameRange,
  yearRange,
  type PeriodType,
  type Range,
} from '../lib/period';
import type { Budget } from '../lib/rollup';

const MAX_AMOUNT = 9999999999.99;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

export interface BudgetFormProps {
  /** Owner name, used in the name of the form. */
  name: string;
  year: number;
  /** The owner's budgets, to refuse dates that one of them already has. */
  budgets: Budget[];
  editing?: Budget;
  disabled: boolean;
  /** A save is under way. */
  busy: boolean;
  /** Reports its own failures. */
  onSave: (amount: string, range: Range) => Promise<void>;
  onCancel: () => void;
}

interface Values {
  amount: string;
  type: PeriodType;
  month: string;
  start: string;
  end: string;
}

/** Why the values cannot be saved, or `null`. */
function refusal(amount: string, range: Range, year: number, others: Budget[]): string | null {
  if (!/^\d+(\.\d{1,2})?$/.test(amount) || Number(amount) > MAX_AMOUNT) {
    return 'Enter an amount of 0 or more with at most 2 decimals';
  }
  if (!DATE.test(range.start) || !DATE.test(range.end)) return 'Enter a start and an end date';
  if (range.end < range.start) return 'The end date is before the start date';
  // Only this year's budgets are loaded, so one elsewhere could be overwritten unseen.
  const inYear = yearRange(year);
  if (range.start > inYear.end || range.end < inYear.start) {
    return 'Switch the year to edit that period';
  }
  if (others.some((other) => sameRange(other, range))) {
    return 'This row already has a budget for these dates';
  }
  return null;
}

export function BudgetForm(props: BudgetFormProps) {
  const { name, year, budgets, editing, disabled, busy, onSave, onCancel } = props;
  const id = useId();
  const [message, setMessage] = useState<string | null>(null);
  const period = editing ? periodOf(editing, year) : { type: 'yearly' as const, month: undefined };
  const { register, handleSubmit, control } = useForm<Values>({
    defaultValues: {
      amount: editing?.amount ?? '',
      type: period.type,
      month: String(period.month ?? new Date().getMonth() + 1),
      start: editing?.start ?? '',
      end: editing?.end ?? '',
    },
  });
  const type = useWatch({ control, name: 'type' });

  const submit = async (values: Values) => {
    if (disabled) return; // Enter must not get past a disabled Save.
    const amount = values.amount.trim();
    const range = {
      yearly: yearRange(year),
      monthly: monthRange(year, Number(values.month)),
      custom: { start: values.start, end: values.end },
    }[values.type];
    const refused = refusal(
      amount,
      range,
      year,
      budgets.filter((budget) => !editing || !sameRange(budget, editing)),
    );
    setMessage(refused);
    if (!refused) await onSave(amount, range);
  };

  return (
    <form
      className="row g-2 align-items-end mt-1"
      aria-label={`${editing ? 'Edit' : 'Add'} budget for ${name}`}
      noValidate
      onSubmit={handleSubmit(submit)}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !busy) onCancel();
      }}
    >
      <div className="col-12 col-sm-auto">
        <label htmlFor={`${id}-amount`} className="form-label">
          Amount
        </label>
        <input
          id={`${id}-amount`}
          type="text"
          inputMode="decimal"
          className="form-control"
          autoFocus
          {...register('amount')}
        />
      </div>
      <div className="col-12 col-sm-auto">
        <label htmlFor={`${id}-type`} className="form-label">
          Period
        </label>
        <select id={`${id}-type`} className="form-select" {...register('type')}>
          <option value="yearly">Yearly</option>
          <option value="monthly">Monthly</option>
          <option value="custom">Custom</option>
        </select>
      </div>
      {type === 'monthly' && (
        <div className="col-12 col-sm-auto">
          <label htmlFor={`${id}-month`} className="form-label">
            Month
          </label>
          <select id={`${id}-month`} className="form-select" {...register('month')}>
            {MONTHS.map((month, i) => (
              <option key={month} value={i + 1}>
                {month}
              </option>
            ))}
          </select>
        </div>
      )}
      {type === 'custom' && (
        <>
          <div className="col-12 col-sm-auto">
            <label htmlFor={`${id}-start`} className="form-label">
              Start date
            </label>
            <input id={`${id}-start`} type="date" className="form-control" {...register('start')} />
          </div>
          <div className="col-12 col-sm-auto">
            <label htmlFor={`${id}-end`} className="form-label">
              End date
            </label>
            <input id={`${id}-end`} type="date" className="form-control" {...register('end')} />
          </div>
        </>
      )}
      <div className="col-12 col-sm-auto d-flex gap-2">
        <button type="submit" className="btn btn-primary" disabled={disabled}>
          Save
        </button>
        <button
          type="button"
          className="btn btn-outline-secondary"
          disabled={busy}
          onClick={onCancel}
        >
          Cancel
        </button>
      </div>
      {message && (
        <div className="col-12 text-danger" role="alert">
          {message}
        </div>
      )}
    </form>
  );
}
