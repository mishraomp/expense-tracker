import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { Fragment, useState } from 'react';
import {
  errorMessage,
  OldBudgetNotClearedError,
  useClearBudget,
  useIsWritingBudget,
  useSaveBudget,
  type Spending,
} from '../api/budgetsApi';
import { isInside, rangeLabel, yearRange, type Range } from '../lib/period';
import { formatMoney, toCents, type Budget, type BudgetNode, type OwnerKind } from '../lib/rollup';
import { BudgetForm } from './BudgetForm';
import { BudgetLine } from './BudgetLine';

export interface BudgetRowProps {
  kind: OwnerKind;
  node: BudgetNode;
  year: number;
  spending: (range: Range) => Spending | undefined;
  /** A request failed, so missing figures are not on their way. */
  unavailable: boolean;
  /** The budgets shown are those of `year`, so changing them is safe. */
  canEdit: boolean;
  /** Shows a message on the page, which outlives this row's lines; `null` removes it. */
  onActionError: (message: string | null) => void;
  /** Category of a subcategory. Many share a name, so messages and labels say whose it is. */
  parentName?: string;
}

const NEW = 'new';
const keyOf = (budget: Budget) => `${budget.start}|${budget.end}`;

export function BudgetRow(props: BudgetRowProps) {
  const { kind, node, year, spending, unavailable, canEdit, onActionError, parentName } = props;
  const name = parentName ? `${node.name} (${parentName})` : node.name;
  const [isOpen, setIsOpen] = useState(false);
  // The open form: `NEW` or the key of the budget being edited.
  const [form, setForm] = useState<{ key: string; year: number } | null>(null);
  // A form belongs to the year it was opened in: "Yearly" would mean another year after a change.
  if (form && form.year !== year) setForm(null);

  const save = useSaveBudget();
  const clear = useClearBudget();
  const owner = { kind, id: node.id };
  const writing = useIsWritingBudget(owner);
  const disabled = !canEdit || writing;

  const openForm = (key: string) => {
    onActionError(null);
    setForm({ key, year });
  };

  const renderForm = (key: string, editing?: Budget) =>
    form?.key === key &&
    form.year === year && (
      <BudgetForm
        name={name}
        year={year}
        budgets={node.budgets}
        editing={editing}
        disabled={disabled}
        busy={writing}
        onCancel={() => {
          onActionError(null);
          setForm(null);
        }}
        onSave={async (amount, range) => {
          onActionError(null);
          const previous = editing && { start: editing.start, end: editing.end };
          try {
            await save.mutateAsync({ owner, amount, range, previous });
          } catch (error) {
            // Shown on the page: the form is gone if the year changed or the row was collapsed.
            onActionError(`${name}: ${errorMessage(error)}`);
            // Nothing was saved, so the form stays open. After a partial failure the new budget
            // exists and saving again would be refused, so it closes.
            if (!(error instanceof OldBudgetNotClearedError)) return;
          }
          setForm((current) => (current?.key === key ? null : current));
        }}
      />
    );

  const clearBudget = async ({ start, end }: Budget) => {
    if (!confirm(`Clear the budget for ${name} ${rangeLabel({ start, end })}?`)) return;
    onActionError(null);
    try {
      await clear.mutateAsync({ owner, range: { start, end } });
    } catch (error) {
      onActionError(`${name}: ${errorMessage(error)}`);
    }
  };

  const spentIn = (range: Range) => {
    const found = spending(range);
    return found && (found[kind].get(node.id) ?? 0);
  };
  const inYear = yearRange(year);
  const yearSpent = spentIn(inYear);

  const row = (
    <VStack gap={2}>
      <HStack gap={2} wrap="wrap" vAlign="center">
        {node.color && (
          <span className="color-dot" style={{ backgroundColor: node.color }} aria-hidden="true" />
        )}
        <Text weight="semibold">{node.name}</Text>
        {node.subs.length > 0 && (
          <Button
            label={`Show ${node.name} subcategories`}
            variant="ghost"
            size="sm"
            aria-expanded={isOpen}
            onClick={() => setIsOpen((open) => !open)}
          >
            Subcategories {isOpen ? '−' : '+'}
          </Button>
        )}
        <span className="push-end">
          <Button
            label={`Add budget to ${name}`}
            variant="secondary"
            size="sm"
            isDisabled={disabled}
            onClick={() => openForm(NEW)}
          >
            Add budget
          </Button>
        </span>
      </HStack>
      {renderForm(NEW)}

      {node.budgets.map((budget) => (
        <Fragment key={keyOf(budget)}>
          <BudgetLine
            name={name}
            label={rangeLabel(budget)}
            budget={toCents(budget.amount)}
            spent={spentIn(budget)}
            unavailable={unavailable}
            note={isInside(budget, inYear) ? undefined : 'not counted in total'}
            onEdit={() => openForm(keyOf(budget))}
            onClear={() => clearBudget(budget)}
            disabled={disabled}
          />
          {renderForm(keyOf(budget), budget)}
        </Fragment>
      ))}
      {node.fromSubs && node.total !== null && (
        <BudgetLine
          name={name}
          label={`${rangeLabel(inYear)} (from subcategories)`}
          budget={node.total}
          spent={yearSpent}
          unavailable={unavailable}
        />
      )}
      {node.budgets.length === 0 && !node.fromSubs && (
        <div className="budget-line text-subtle">
          {yearSpent !== undefined
            ? `not set, spent ${formatMoney(yearSpent)}`
            : unavailable
              ? 'unavailable'
              : 'loading'}
        </div>
      )}

      {isOpen && (
        <ul className="stack-list budget-row__subs">
          {node.subs.map((sub) => (
            <BudgetRow
              key={sub.id}
              kind="subcategory"
              parentName={node.name}
              node={sub}
              year={year}
              spending={spending}
              unavailable={unavailable}
              canEdit={canEdit}
              onActionError={onActionError}
            />
          ))}
        </ul>
      )}
    </VStack>
  );

  return <li>{kind === 'category' ? <Card>{row}</Card> : row}</li>;
}
