import { Button } from '@astryxdesign/core/Button';
import { useForm } from 'react-hook-form';
import type { CreateExpenseItemInput } from '../types/expense-item.types';
import type { Category } from '../types/expense.types';
import { useTaxRates } from '../api/taxRateApi';
import SubcategorySelector from '../../subcategories/components/SubcategorySelector';
import { useEffect, useRef } from 'react';

interface ExpenseItemFormProps {
  /** Available categories for selection */
  categories: Category[];
  /** Called when an item is added */
  onAddItem: (item: CreateExpenseItemInput) => void;
  /** Whether form is disabled */
  disabled?: boolean;
  /** Default category from parent expense */
  defaultCategoryId?: string;
  /** Default subcategory from parent expense */
  defaultSubcategoryId?: string;
  /** Parent expense amount for validation */
  expenseAmount?: number;
  /** Current total of existing items */
  currentItemsTotal?: number;
  /** Tax boxes to start with: the expense's own, so that its first item keeps its tax */
  defaultGstApplicable?: boolean;
  defaultPstApplicable?: boolean;
}

/**
 * Inline form for adding expense items.
 * Used within ExpenseForm to add line items to an expense.
 */
export default function ExpenseItemForm({
  categories,
  onAddItem,
  disabled = false,
  defaultCategoryId,
  defaultSubcategoryId,
  expenseAmount,
  currentItemsTotal = 0,
  defaultGstApplicable = false,
  defaultPstApplicable = false,
}: ExpenseItemFormProps) {
  const {
    register,
    handleSubmit,
    formState: { errors },
    reset,
    watch,
    setValue,
    setError,
    clearErrors,
  } = useForm<CreateExpenseItemInput>({
    defaultValues: {
      categoryId: defaultCategoryId,
      subcategoryId: defaultSubcategoryId,
      gstApplicable: defaultGstApplicable,
      pstApplicable: defaultPstApplicable,
    },
  });

  const taxRates = useTaxRates();
  const selectedCategoryId = watch('categoryId');
  const itemAmount = watch('amount');
  const previousCategoryIdRef = useRef<string | undefined>(undefined);

  // Calculate remaining budget for validation
  const remainingBudget = expenseAmount ? expenseAmount - currentItemsTotal : undefined;
  const wouldExceedBudget = remainingBudget !== undefined && itemAmount > remainingBudget;

  // Clear subcategory when category changes
  useEffect(() => {
    if (
      previousCategoryIdRef.current !== undefined &&
      previousCategoryIdRef.current !== selectedCategoryId
    ) {
      setValue('subcategoryId', undefined);
    }
    previousCategoryIdRef.current = selectedCategoryId;
  }, [selectedCategoryId, setValue]);

  // Update defaults when parent expense category changes
  useEffect(() => {
    if (defaultCategoryId && !selectedCategoryId) {
      setValue('categoryId', defaultCategoryId);
    }
  }, [defaultCategoryId, selectedCategoryId, setValue]);

  useEffect(() => {
    if (defaultSubcategoryId && !watch('subcategoryId')) {
      setValue('subcategoryId', defaultSubcategoryId);
    }
  }, [defaultSubcategoryId, setValue, watch]);

  const handleAddItem = handleSubmit((data: CreateExpenseItemInput) => {
    // Validate amount won't exceed expense total
    if (remainingBudget !== undefined && data.amount > remainingBudget) {
      setError('amount', {
        type: 'manual',
        message: `Exceeds remaining $${remainingBudget.toFixed(2)}`,
      });
      return;
    }
    clearErrors('amount');

    onAddItem({
      name: data.name.trim(),
      amount: data.amount,
      categoryId: data.categoryId || undefined,
      subcategoryId: data.subcategoryId || undefined,
      notes: data.notes?.trim() || undefined,
      gstApplicable: data.gstApplicable,
      pstApplicable: data.pstApplicable,
    });
    // Reset form but keep category/subcategory for convenience
    reset({
      name: '',
      amount: undefined,
      categoryId: selectedCategoryId,
      subcategoryId: watch('subcategoryId'),
      notes: '',
      gstApplicable: false,
      pstApplicable: false,
    });
  });

  // Handle Enter key to add item (since we're not using a form element)
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleAddItem();
    }
  };

  return (
    <div className="inset" onKeyDown={handleKeyDown}>
      <div className="item-grid">
        <div className="field">
          <label htmlFor="itemName" className="field__label">
            Item Name <span className="text-over">*</span>
          </label>
          <input
            type="text"
            className="field__control"
            id="itemName"
            placeholder="e.g., tshirt"
            disabled={disabled}
            {...register('name', {
              required: 'Name is required',
              maxLength: { value: 200, message: 'Max 200 characters' },
            })}
          />
          {errors.name && <div className="field__error">{errors.name.message}</div>}
        </div>

        <div className="field">
          <label htmlFor="itemAmount" className="field__label">
            Amount <span className="text-over">*</span>
            {remainingBudget !== undefined && (
              <span className={remainingBudget <= 0 ? 'text-over' : 'text-subtle'}>
                {' '}
                (${remainingBudget.toFixed(2)} left)
              </span>
            )}
          </label>
          <div>
            <input
              type="number"
              step="0.01"
              className="field__control"
              id="itemAmount"
              placeholder="0.00"
              disabled={disabled || remainingBudget === 0}
              {...register('amount', {
                required: 'Amount required',
                min: { value: 0.01, message: 'Must be positive' },
                valueAsNumber: true,
              })}
            />
            {errors.amount && <div className="field__error">{errors.amount.message}</div>}
            {wouldExceedBudget && !errors.amount && (
              <div className="field__error">Exceeds remaining budget</div>
            )}
          </div>
        </div>

        <div className="field">
          <label htmlFor="itemCategory" className="field__label">
            Category
          </label>
          <select
            className="field__control"
            id="itemCategory"
            disabled={disabled}
            {...register('categoryId')}
          >
            <option value="">Use parent</option>
            {categories?.map((cat) => (
              <option key={cat.id} value={cat.id}>
                {cat.name}
              </option>
            ))}
          </select>
        </div>

        <div className="field">
          <SubcategorySelector
            categoryId={selectedCategoryId || defaultCategoryId}
            value={watch('subcategoryId') || ''}
            onChange={(val) => setValue('subcategoryId', val || undefined)}
            disabled={disabled}
            size="sm"
            label="Subcategory"
            placeholder="Use parent"
          />
        </div>

        <div className="field">
          <label htmlFor="itemNotes" className="field__label">
            Notes
          </label>
          <input
            type="text"
            className="field__control"
            id="itemNotes"
            placeholder=""
            disabled={disabled}
            maxLength={500}
            {...register('notes', {
              maxLength: { value: 500, message: 'Max 500 characters' },
            })}
          />
        </div>

        <div className="field">
          <span className="field__label">Tax</span>
          <div className="checks">
            <div className="check" title={`GST ${taxRates.gstRate}%`}>
              <input
                type="checkbox"
                id="itemGstApplicable"
                disabled={disabled}
                {...register('gstApplicable')}
              />
              <label htmlFor="itemGstApplicable">GST</label>
            </div>
            <div className="check" title={`PST ${taxRates.pstRate}%`}>
              <input
                type="checkbox"
                id="itemPstApplicable"
                disabled={disabled}
                {...register('pstApplicable')}
              />
              <label htmlFor="itemPstApplicable">PST</label>
            </div>
          </div>
        </div>

        <div className="field">
          <Button
            label="Add item"
            variant="primary"
            size="sm"
            isIconOnly
            icon={<i className="bi bi-plus-lg" aria-hidden="true" />}
            isDisabled={disabled || wouldExceedBudget || remainingBudget === 0}
            tooltip={
              wouldExceedBudget
                ? 'Amount exceeds remaining budget'
                : remainingBudget === 0
                  ? 'No budget remaining'
                  : 'Add item'
            }
            onClick={() => void handleAddItem()}
          />
        </div>
      </div>
    </div>
  );
}
