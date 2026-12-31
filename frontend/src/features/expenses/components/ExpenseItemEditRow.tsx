import { Badge } from '@astryxdesign/core/Badge';
import { Button } from '@astryxdesign/core/Button';
import { HStack } from '@astryxdesign/core/Stack';
import { useState } from 'react';
import type { ExpenseItem } from '../types/expense-item.types';
import type { Category } from '../types/expense.types';
import { useUpdateExpenseItem, useDeleteExpenseItem } from '../api/expenseItemApi';
import { useTaxRates } from '../api/taxRateApi';
import SubcategorySelector from '../../subcategories/components/SubcategorySelector';

interface ExpenseItemEditRowProps {
  item: ExpenseItem;
  expenseId: string;
  categories: Category[];
  expenseAmount: number;
  currentItemsTotalExcludingThis: number;
  onUpdated?: () => void;
}

/**
 * Inline editable row for an existing expense item.
 * Shows in display mode by default, switches to edit mode on click.
 */
export default function ExpenseItemEditRow({
  item,
  expenseId,
  categories,
  expenseAmount,
  currentItemsTotalExcludingThis,
  onUpdated,
}: ExpenseItemEditRowProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [editName, setEditName] = useState(item.name);
  const [editAmount, setEditAmount] = useState(item.amount.toString());
  const [editCategoryId, setEditCategoryId] = useState(item.categoryId || '');
  const [editSubcategoryId, setEditSubcategoryId] = useState(item.subcategoryId || '');
  const [editNotes, setEditNotes] = useState(item.notes || '');
  const [editGstApplicable, setEditGstApplicable] = useState(item.gstApplicable ?? false);
  const [editPstApplicable, setEditPstApplicable] = useState(item.pstApplicable ?? false);
  const [showDeleteConfirm, setShowDeleteConfirm] = useState(false);

  const updateMutation = useUpdateExpenseItem();
  const deleteMutation = useDeleteExpenseItem();
  const taxRates = useTaxRates();

  const getCategoryName = (categoryId: string | null) => {
    if (!categoryId) return 'Parent';
    const cat = categories.find((c) => c.id === categoryId);
    return cat?.name || 'Unknown';
  };

  const handleSave = async () => {
    await updateMutation.mutateAsync({
      expenseId,
      itemId: item.id,
      data: {
        name: editName.trim(),
        amount: parseFloat(editAmount),
        categoryId: editCategoryId || null,
        subcategoryId: editSubcategoryId || null,
        notes: editNotes.trim() || null,
        gstApplicable: editGstApplicable,
        pstApplicable: editPstApplicable,
      },
    });
    setIsEditing(false);
    onUpdated?.();
  };

  const handleDelete = async () => {
    await deleteMutation.mutateAsync({ expenseId, itemId: item.id });
    setShowDeleteConfirm(false);
    onUpdated?.();
  };

  const handleCancel = () => {
    setEditName(item.name);
    setEditAmount(item.amount.toString());
    setEditCategoryId(item.categoryId || '');
    setEditSubcategoryId(item.subcategoryId || '');
    setEditNotes(item.notes || '');
    setEditGstApplicable(item.gstApplicable ?? false);
    setEditPstApplicable(item.pstApplicable ?? false);
    setIsEditing(false);
  };

  const isLoading = updateMutation.isPending || deleteMutation.isPending;

  // Validation: Check if edited amount would exceed expense total
  const remainingBudget = expenseAmount - currentItemsTotalExcludingThis;
  const parsedEditAmount = parseFloat(editAmount) || 0;
  const wouldExceedBudget = parsedEditAmount > remainingBudget;

  // Delete confirmation dialog
  if (showDeleteConfirm) {
    return (
      <tr>
        <td colSpan={7}>
          <HStack justify="between" vAlign="center" gap={2} wrap="wrap">
            <span role="alert">Delete "{item.name}"?</span>
            <HStack gap={2}>
              <Button
                label={isLoading ? 'Deleting...' : 'Delete'}
                variant="destructive"
                size="sm"
                isDisabled={isLoading}
                onClick={handleDelete}
              />
              <Button
                label="Cancel"
                variant="secondary"
                size="sm"
                isDisabled={isLoading}
                onClick={() => setShowDeleteConfirm(false)}
              />
            </HStack>
          </HStack>
        </td>
      </tr>
    );
  }

  // Edit mode
  if (isEditing) {
    return (
      <tr>
        <td data-label="Name">
          <input
            type="text"
            className="field__control"
            aria-label="Item name"
            value={editName}
            onChange={(e) => setEditName(e.target.value)}
            disabled={isLoading}
          />
        </td>
        <td data-label="Amount">
          <div>
            <input
              type="number"
              step="0.01"
              className="field__control"
              aria-label="Item amount"
              value={editAmount}
              onChange={(e) => setEditAmount(e.target.value)}
              disabled={isLoading}
              title={wouldExceedBudget ? `Max: $${remainingBudget.toFixed(2)}` : ''}
            />
            {wouldExceedBudget && (
              <div className="field__error">Max: ${remainingBudget.toFixed(2)}</div>
            )}
          </div>
        </td>
        <td data-label="Category">
          <select
            className="field__control"
            aria-label="Item category"
            value={editCategoryId}
            onChange={(e) => {
              setEditCategoryId(e.target.value);
              setEditSubcategoryId('');
            }}
            disabled={isLoading}
          >
            <option value="">Parent</option>
            {categories.map((cat) => (
              <option key={cat.id} value={cat.id}>
                {cat.name}
              </option>
            ))}
          </select>
        </td>
        <td data-label="Subcategory">
          <SubcategorySelector
            categoryId={editCategoryId || undefined}
            value={editSubcategoryId}
            onChange={(val) => setEditSubcategoryId(val)}
            disabled={isLoading}
            size="sm"
            hideLabel={true}
            placeholder="Parent"
          />
        </td>
        <td data-label="Taxes" className="center">
          <div className="checks">
            <div className="check" title={`GST ${taxRates.gstRate}%`}>
              <input
                type="checkbox"
                aria-label="GST"
                checked={editGstApplicable}
                onChange={(e) => setEditGstApplicable(e.target.checked)}
                disabled={isLoading}
              />
              GST
            </div>
            <div className="check" title={`PST ${taxRates.pstRate}%`}>
              <input
                type="checkbox"
                aria-label="PST"
                checked={editPstApplicable}
                onChange={(e) => setEditPstApplicable(e.target.checked)}
                disabled={isLoading}
              />
              PST
            </div>
          </div>
        </td>
        <td data-label="Total" className="num">
          <strong>
            $
            {(
              parsedEditAmount +
              (editGstApplicable ? parsedEditAmount * (taxRates.gstRate / 100) : 0) +
              (editPstApplicable ? parsedEditAmount * (taxRates.pstRate / 100) : 0)
            ).toFixed(2)}
          </strong>
        </td>
        <td className="num">
          <HStack gap={1} justify="end">
            <Button
              label="Save"
              tooltip="Save"
              size="sm"
              isIconOnly
              icon={<i className="bi bi-check" aria-hidden="true" />}
              variant="primary"
              isDisabled={isLoading || !editName.trim() || !editAmount || wouldExceedBudget}
              onClick={handleSave}
            />
            <Button
              label="Cancel"
              tooltip="Cancel"
              size="sm"
              isIconOnly
              icon={<i className="bi bi-x" aria-hidden="true" />}
              variant="secondary"
              isDisabled={isLoading}
              onClick={handleCancel}
            />
          </HStack>
        </td>
      </tr>
    );
  }

  // Calculate total with tax for display
  const gstAmount = item.gstApplicable ? item.amount * (taxRates.gstRate / 100) : 0;
  const pstAmount = item.pstApplicable ? item.amount * (taxRates.pstRate / 100) : 0;
  const totalWithTax = item.amount + gstAmount + pstAmount;

  const getSubcategoryName = (subcategoryId: string | null) => {
    if (!subcategoryId) return '-';
    return item.subcategory?.name || '-';
  };

  // Display mode
  return (
    <tr className="cursor-pointer" onClick={() => setIsEditing(true)} title="Click to edit">
      <td data-label="Name" title={item.name}>
        {item.name}
      </td>
      <td data-label="Amount" className="num">
        ${item.amount.toFixed(2)}
      </td>
      <td data-label="Category">{getCategoryName(item.categoryId)}</td>
      <td data-label="Subcategory">{getSubcategoryName(item.subcategoryId)}</td>
      <td data-label="Taxes" className="center">
        {item.gstApplicable && <Badge label="GST" />}
        {item.pstApplicable && <Badge label="PST" />}
        {!item.gstApplicable && !item.pstApplicable && <span className="text-subtle">-</span>}
      </td>
      <td data-label="Total" className="num">
        <strong>${totalWithTax.toFixed(2)}</strong>
      </td>
      <td className="num">
        <HStack gap={1} justify="end">
          <Button
            label={`Edit ${item.name}`}
            tooltip="Edit item"
            variant="ghost"
            size="sm"
            isIconOnly
            icon={<i className="bi bi-pencil" aria-hidden="true" />}
            onClick={(e) => {
              e.stopPropagation();
              setIsEditing(true);
            }}
          />
          <Button
            label="Delete item"
            tooltip="Delete item"
            variant="ghost"
            size="sm"
            isIconOnly
            icon={<i className="bi bi-trash" aria-hidden="true" />}
            onClick={(e) => {
              e.stopPropagation();
              setShowDeleteConfirm(true);
            }}
          />
        </HStack>
      </td>
    </tr>
  );
}
