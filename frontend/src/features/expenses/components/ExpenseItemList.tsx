import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import type { CreateExpenseItemInput } from '../types/expense-item.types';
import type { Category } from '../types/expense.types';
import { useTaxRates } from '../api/taxRateApi';

interface ExpenseItemListProps {
  /** List of items to display */
  items: CreateExpenseItemInput[];
  /** Available categories for displaying names */
  categories: Category[];
  /** Called when an item is removed */
  onRemoveItem: (index: number) => void;
  /** Whether list is disabled */
  disabled?: boolean;
}

/**
 * Display list of expense items with ability to remove.
 * Used in ExpenseForm to show items before saving.
 */
export default function ExpenseItemList({
  items,
  categories,
  onRemoveItem,
  disabled = false,
}: ExpenseItemListProps) {
  const taxRates = useTaxRates();
  if (items.length === 0) {
    return null;
  }

  const gstRate = taxRates.gstRate / 100;
  const pstRate = taxRates.pstRate / 100;
  const getCategoryName = (categoryId?: string) => {
    if (!categoryId) return 'Parent';
    const cat = categories.find((c) => c.id === categoryId);
    return cat?.name || 'Unknown';
  };

  const totalAmount = items.reduce((sum, item) => sum + item.amount, 0);
  const totalGST = items.reduce((sum, item) => {
    return sum + (item.gstApplicable ? item.amount * gstRate : 0);
  }, 0);
  const totalPST = items.reduce((sum, item) => {
    return sum + (item.pstApplicable ? item.amount * pstRate : 0);
  }, 0);
  const totalTax = totalGST + totalPST;
  const totalWithTax = totalAmount + totalTax;

  return (
    <VStack gap={2}>
      <HStack justify="between" vAlign="center" gap={2}>
        <small className="text-subtle strong">Items ({items.length})</small>
        <div className="num">
          {totalTax > 0 && (
            <div className="text-subtle">
              Subtotal: <strong>${totalAmount.toFixed(2)}</strong> + Tax:{' '}
              <strong>${totalTax.toFixed(2)}</strong>
            </div>
          )}
          <div>
            Total: <strong>${(totalTax > 0 ? totalWithTax : totalAmount).toFixed(2)}</strong>
          </div>
        </div>
      </HStack>
      <div className="scroll-x stack-table">
        <table className="data-table expense-item-table">
          <thead>
            <tr>
              <th className="col-name">Name</th>
              <th className="col-amount num">Amount</th>
              <th className="col-tax num">Tax</th>
              <th className="col-total num">Total</th>
              <th className="col-category">Category</th>
              <th className="col-notes">Notes</th>
              <th className="col-actions"></th>
            </tr>
          </thead>
          <tbody>
            {items.map((item, index) => {
              const itemGST = item.gstApplicable ? item.amount * gstRate : 0;
              const itemPST = item.pstApplicable ? item.amount * pstRate : 0;
              const itemTax = itemGST + itemPST;
              const itemTotal = item.amount + itemTax;

              return (
                <tr key={index}>
                  <td data-label="Name" title={item.name}>
                    {item.name}
                  </td>
                  <td data-label="Amount" className="num">
                    ${item.amount.toFixed(2)}
                  </td>
                  <td data-label="Tax" className="num">
                    {itemTax > 0 ? (
                      <span className="strong">${itemTax.toFixed(2)}</span>
                    ) : (
                      <span className="text-subtle">-</span>
                    )}
                  </td>
                  <td data-label="Total" className="num">
                    {itemTax > 0 ? (
                      <span className="strong">${itemTotal.toFixed(2)}</span>
                    ) : (
                      <span>${item.amount.toFixed(2)}</span>
                    )}
                  </td>
                  <td data-label="Category">{getCategoryName(item.categoryId)}</td>
                  <td
                    data-label="Notes"
                    className="truncate text-subtle cell-truncate-md"
                    title={item.notes || ''}
                  >
                    {item.notes || '-'}
                  </td>
                  <td className="num">
                    <Button
                      label="Remove item"
                      tooltip="Remove item"
                      variant="ghost"
                      size="sm"
                      isIconOnly
                      icon={<i className="bi bi-x-circle" aria-hidden="true" />}
                      onClick={() => onRemoveItem(index)}
                      isDisabled={disabled}
                    />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </VStack>
  );
}
