import { Badge } from '@astryxdesign/core/Badge';
import { Button } from '@astryxdesign/core/Button';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { useState } from 'react';
import type { ExpenseItem, CreateExpenseItemInput } from '../types/expense-item.types';
import type { Category } from '../types/expense.types';
import { useExpenseItems, useCreateExpenseItem } from '../api/expenseItemApi';
import ExpenseItemEditRow from './ExpenseItemEditRow';
import ExpenseItemForm from './ExpenseItemForm';

interface ExpenseItemsManagerProps {
  expenseId: string;
  expenseAmount: number;
  categories: Category[];
  defaultCategoryId?: string;
  defaultSubcategoryId?: string;
  expenseGstApplicable?: boolean;
  expensePstApplicable?: boolean;
}

/**
 * Component for managing expense items in edit mode.
 * Displays existing items with inline edit capability and add new item form.
 */
export default function ExpenseItemsManager({
  expenseId,
  expenseAmount,
  categories,
  defaultCategoryId,
  defaultSubcategoryId,
  expenseGstApplicable,
  expensePstApplicable,
}: ExpenseItemsManagerProps) {
  const [showAddForm, setShowAddForm] = useState(false);
  const { data: itemsData, isLoading } = useExpenseItems(expenseId);
  const createItem = useCreateExpenseItem();

  const items = itemsData?.data || [];
  const totalAmount = itemsData?.summary?.totalAmount || 0;

  const handleAddItem = async (item: CreateExpenseItemInput) => {
    await createItem.mutateAsync({ expenseId, data: item });
    // Note: No need to call refetch() - TanStack Query automatically refetches
    // via onSuccess invalidation in useCreateExpenseItem
  };

  if (isLoading) {
    return <Spinner label="Loading items..." />;
  }

  return (
    <VStack gap={2}>
      <HStack justify="between" vAlign="center" gap={2}>
        <HStack gap={2} vAlign="center">
          <span className="strong">Line Items</span>
          {items.length > 0 && <Badge label={String(items.length)} />}
        </HStack>
        {items.length > 0 && (
          <span className="text-subtle">
            Total: <strong>${totalAmount.toFixed(2)}</strong>
          </span>
        )}
      </HStack>

      {items.length > 0 && (
        <div className="scroll-x stack-table">
          <table className="data-table expense-item-table">
            <thead>
              <tr>
                <th className="col-name">Name</th>
                <th className="col-amount num">Amount</th>
                <th className="col-category">Category</th>
                <th className="col-subcategory">Subcategory</th>
                <th className="col-tax center">Tax</th>
                <th className="col-total num">Total</th>
                <th className="col-actions"></th>
              </tr>
            </thead>
            <tbody>
              {items.map((item: ExpenseItem) => (
                <ExpenseItemEditRow
                  key={item.id}
                  item={item}
                  expenseId={expenseId}
                  categories={categories}
                  expenseAmount={expenseAmount}
                  currentItemsTotalExcludingThis={totalAmount - item.amount}
                  // No onUpdated needed - TanStack Query auto-refetches via onSuccess invalidation
                />
              ))}
            </tbody>
          </table>
        </div>
      )}

      {items.length === 0 && !showAddForm && (
        <VStack gap={2} hAlign="center">
          <span className="text-subtle">No line items yet.</span>
          <Button
            label="Add Item"
            variant="secondary"
            size="sm"
            icon={<i className="bi bi-plus-lg" aria-hidden="true" />}
            onClick={() => setShowAddForm(true)}
          />
        </VStack>
      )}

      {showAddForm && (
        <VStack gap={1}>
          <ExpenseItemForm
            categories={categories}
            onAddItem={(item) => {
              handleAddItem(item);
              // Keep form open for adding more items
            }}
            disabled={createItem.isPending}
            defaultCategoryId={defaultCategoryId}
            defaultSubcategoryId={defaultSubcategoryId}
            expenseAmount={expenseAmount}
            currentItemsTotal={totalAmount}
            defaultGstApplicable={items.length === 0 && expenseGstApplicable}
            defaultPstApplicable={items.length === 0 && expensePstApplicable}
          />
          <HStack justify="end">
            <Button
              label="Done adding items"
              variant="ghost"
              size="sm"
              onClick={() => setShowAddForm(false)}
            />
          </HStack>
        </VStack>
      )}

      {items.length > 0 && !showAddForm && (
        <HStack>
          <Button
            label="Add Item"
            variant="secondary"
            size="sm"
            icon={<i className="bi bi-plus-lg" aria-hidden="true" />}
            onClick={() => setShowAddForm(true)}
          />
        </HStack>
      )}
    </VStack>
  );
}
