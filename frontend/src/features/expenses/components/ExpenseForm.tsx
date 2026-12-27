import { Badge } from '@astryxdesign/core/Badge';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { useState, useEffect, useRef, useCallback } from 'react';
import { useForm } from 'react-hook-form';
import type { CreateExpenseInput, Expense } from '../types/expense.types';
import type { CreateExpenseItemInput } from '../types/expense-item.types';
import { useCreateExpense, useUpdateExpense } from '../api/expenseApi';
import { useExpenseItems } from '../api/expenseItemApi';
import { useCategories } from '../api/categoryApi';
import { useTags, useCreateTag } from '../api/tagApi';
import SubcategorySelector from '../../subcategories/components/SubcategorySelector';
import UploadWidget from '../../attachments/UploadWidget';
import { useDriveStore } from '@/stores/drive';
import AttachmentList from '../../attachments/AttachmentList';
import { listAttachments } from '@/services/api';
import ExpenseItemForm from './ExpenseItemForm';
import ExpenseItemList from './ExpenseItemList';
import ExpenseItemsManager from './ExpenseItemsManager';
import { TagSelector } from '@/components/tags';

interface ExpenseFormProps {
  expense?: Expense | null;
  onSuccess?: () => void;
  onCancel?: () => void;
}

export default function ExpenseForm({ expense, onSuccess, onCancel }: ExpenseFormProps) {
  const {
    register,
    handleSubmit,
    formState: { errors, dirtyFields },
    reset,
    watch,
    setValue,
    getValues,
  } = useForm<CreateExpenseInput>({
    // Use local date (YYYY-MM-DD) instead of UTC to avoid off-by-one
    defaultValues: {
      date: (() => {
        const d = new Date();
        const y = d.getFullYear();
        const m = String(d.getMonth() + 1).padStart(2, '0');
        const day = String(d.getDate()).padStart(2, '0');
        return `${y}-${m}-${day}`;
      })(),
    },
  });

  register('subcategoryId', { required: 'Subcategory is required' });

  const createExpense = useCreateExpense();
  const previousCategoryIdRef = useRef<string | undefined>(undefined);
  const updateExpense = useUpdateExpense();
  const { data: categories, isLoading: categoriesLoading } = useCategories();

  // Fetch expense items in edit mode to determine if panel should be expanded
  const { data: expenseItemsData } = useExpenseItems(expense?.id || '');
  const hasLineItems = (expenseItemsData?.data?.length ?? 0) > 0;
  const { data: tags = [], isLoading: tagsLoading } = useTags();
  const createTag = useCreateTag();
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [isRecurring, setIsRecurring] = useState(false);
  const [showItems, setShowItems] = useState(false);
  const [showLineItemsPanel, setShowLineItemsPanel] = useState(false); // For edit mode
  const [showAttachmentsPanel, setShowAttachmentsPanel] = useState(false); // Always collapsed by default
  const [items, setItems] = useState<CreateExpenseItemInput[]>([]);
  const [selectedTagIds, setSelectedTagIds] = useState<string[]>([]);
  const [tagsMissing, setTagsMissing] = useState(false);
  const [savedExpenseId, setSavedExpenseId] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<
    Array<{
      id: string;
      originalFilename: string;
      mimeType: string;
      sizeBytes: number;
      webViewLink: string;
      status: string;
      createdAt: string;
    }>
  >([]);
  const [attachmentsLoading, setAttachmentsLoading] = useState(false);
  const [attachmentsError, setAttachmentsError] = useState<string | null>(null);

  const fetchAttachments = useCallback(async () => {
    if (!savedExpenseId) return;
    setAttachmentsLoading(true);
    setAttachmentsError(null);
    try {
      const resp = await listAttachments('expense', savedExpenseId);
      // API returns array directly
      setAttachments(resp.data);
    } catch (e) {
      const err = e as Error & { response?: { data?: { message?: string } } };
      setAttachmentsError(
        err.response?.data?.message || err.message || 'Failed to load attachments',
      );
    } finally {
      setAttachmentsLoading(false);
    }
  }, [savedExpenseId]);

  const isEditMode = !!expense;
  // Drive OAuth state
  const {
    connected: driveConnected,
    connecting: driveConnecting,
    error: driveError,
    checkStatus: checkDriveStatus,
    beginConnect: beginDriveConnect,
    revoke: revokeDrive,
  } = useDriveStore();

  useEffect(() => {
    void checkDriveStatus();
  }, [checkDriveStatus]);

  // Reset form when expense prop changes (edit mode)
  useEffect(() => {
    if (expense) {
      const serverGst = expense.gstAmount ?? 0;
      const serverPst = expense.pstAmount ?? 0;
      const serverTax = serverGst + serverPst;
      const serverTotal = expense.amount;
      const serverSubtotal =
        expense.gstApplicable || expense.pstApplicable
          ? Math.max(serverTotal - serverTax, 0)
          : serverTotal;

      previousCategoryIdRef.current = expense.categoryId;
      setTagsMissing(false);
      reset({
        amount: serverSubtotal,
        date: expense.date,
        categoryId: expense.categoryId,
        subcategoryId: expense.subcategoryId || undefined,
        description: expense.description || '',
        gstApplicable: expense.gstApplicable ?? false,
        pstApplicable: expense.pstApplicable ?? false,
      });
      setIsRecurring(false);
      setShowItems(false);
      // Don't set showLineItemsPanel here - let the effect below handle it based on items
      setShowAttachmentsPanel(false); // Keep attachments collapsed
      setItems([]);
      setSelectedTagIds(expense.tags?.map((t) => t.id) || []);
      setSavedExpenseId(expense.id); // Show upload section for existing expense
    } else {
      const d = new Date();
      const y = d.getFullYear();
      const m = String(d.getMonth() + 1).padStart(2, '0');
      const day = String(d.getDate()).padStart(2, '0');
      reset({ date: `${y}-${m}-${day}` });
      setIsRecurring(false);
      setShowItems(false);
      setShowLineItemsPanel(false);
      setShowAttachmentsPanel(false);
      setItems([]);
      setSelectedTagIds([]);
      setSavedExpenseId(null);
    }
  }, [expense, reset]);

  // Fetch attachments whenever we enter edit mode or a new expense is created/saved
  useEffect(() => {
    void fetchAttachments();
  }, [fetchAttachments]);

  // Expand line items panel in edit mode only if there are items
  useEffect(() => {
    if (expense && hasLineItems) {
      setShowLineItemsPanel(true);
    } else if (expense && !hasLineItems) {
      setShowLineItemsPanel(false);
    }
  }, [expense, hasLineItems]);

  const selectedCategoryId = watch('categoryId');

  // Clear subcategory only when category changes (not on initial load/edit)
  useEffect(() => {
    if (
      previousCategoryIdRef.current !== undefined &&
      previousCategoryIdRef.current !== selectedCategoryId
    ) {
      setValue('subcategoryId', undefined);
    }
    previousCategoryIdRef.current = selectedCategoryId;
  }, [selectedCategoryId, setValue]);

  const onSubmit = async (data: CreateExpenseInput) => {
    if (selectedTagIds.length === 0) {
      setTagsMissing(true);
      return;
    }
    setIsSubmitting(true);
    try {
      if (isEditMode) {
        await updateExpense.mutateAsync({
          id: expense.id,
          data: { ...data, tagIds: selectedTagIds },
        });
        setSavedExpenseId(expense.id);
      } else {
        const submitData = {
          ...data,
          recurring: isRecurring,
          recurrenceFrequency: isRecurring ? data.recurrenceFrequency : undefined,
          numberOfRecurrences: isRecurring ? data.numberOfRecurrences : undefined,
          items: items.length > 0 ? items : undefined,
          tagIds: selectedTagIds,
        };
        const result = await createExpense.mutateAsync(submitData);
        setSavedExpenseId(result.id); // Show upload section after successful create
        setItems([]); // Clear items after successful create
        setShowItems(false);
        setSelectedTagIds([]); // Clear tags after successful create
      }
      // Don't reset form here - keep it populated to allow uploads
      onSuccess?.();
      // Error toast is handled in the mutation
    } finally {
      setIsSubmitting(false);
    }
  };

  const handleCancel = () => {
    reset();
    setSavedExpenseId(null);
    setItems([]);
    setShowItems(false);
    setSelectedTagIds([]);
    setTagsMissing(false);
    onCancel?.();
  };

  // Live description character count
  const descriptionValue = watch('description') || '';
  const descriptionLength = descriptionValue.length;

  const watchedAmount = watch('amount') ?? 0;
  const watchedGstApplicable = watch('gstApplicable') ?? false;
  const watchedPstApplicable = watch('pstApplicable') ?? false;
  const taxInputsDirty =
    !!dirtyFields.amount || !!dirtyFields.gstApplicable || !!dirtyFields.pstApplicable;
  const useServerTaxAmounts = isEditMode && !!expense && !taxInputsDirty;

  const serverGstForDisplay = expense?.gstAmount ?? 0;
  const serverPstForDisplay = expense?.pstAmount ?? 0;
  const serverTaxForDisplay = serverGstForDisplay + serverPstForDisplay;
  const serverTotalForDisplay = expense?.amount ?? 0;
  const serverSubtotalForDisplay =
    expense?.gstApplicable || expense?.pstApplicable
      ? Math.max(serverTotalForDisplay - serverTaxForDisplay, 0)
      : serverTotalForDisplay;

  const subtotalForDisplay = useServerTaxAmounts ? serverSubtotalForDisplay : watchedAmount;
  const gstAmountForDisplay = useServerTaxAmounts
    ? serverGstForDisplay
    : watchedGstApplicable
      ? subtotalForDisplay * 0.05
      : 0;
  const pstAmountForDisplay = useServerTaxAmounts
    ? serverPstForDisplay
    : watchedPstApplicable
      ? subtotalForDisplay * 0.07
      : 0;
  const totalTaxForDisplay = gstAmountForDisplay + pstAmountForDisplay;
  const totalWithTaxForDisplay = useServerTaxAmounts
    ? serverTotalForDisplay
    : subtotalForDisplay + totalTaxForDisplay;

  return (
    <VStack gap={4}>
      <form onSubmit={handleSubmit(onSubmit, () => setTagsMissing(selectedTagIds.length === 0))}>
        <div className="form-grid">
          <div className="field">
            <label htmlFor="amount" className="field__label">
              Amount <span className="text-over">*</span>
            </label>
            <div className="field">
              <input
                type="number"
                step="0.01"
                className="field__control"
                id="amount"
                aria-invalid={!!errors.amount}
                placeholder="0.00"
                aria-label="Expense amount"
                aria-describedby="amount-error"
                aria-required="true"
                {...register('amount', {
                  required: 'Amount is required',
                  min: { value: 0.01, message: 'Amount must be positive' },
                  valueAsNumber: true,
                })}
              />
              {errors.amount && (
                <div id="amount-error" className="field__error">
                  {errors.amount.message}
                </div>
              )}
            </div>
          </div>

          <div className="field">
            <label htmlFor="date" className="field__label">
              Date <span className="text-over">*</span>
            </label>
            <input
              type="date"
              className="field__control"
              id="date"
              aria-invalid={!!errors.date}
              aria-label="Expense date"
              aria-describedby="date-error"
              aria-required="true"
              {...register('date', { required: 'Date is required' })}
            />
            {errors.date && (
              <div id="date-error" className="field__error">
                {errors.date.message}
              </div>
            )}
          </div>

          <div className="field span-all">
            <label htmlFor="categoryId" className="field__label">
              Category <span className="text-over">*</span>
            </label>
            <select
              className="field__control"
              id="categoryId"
              aria-invalid={!!errors.categoryId}
              aria-label="Expense category"
              aria-describedby="category-error"
              aria-required="true"
              disabled={categoriesLoading}
              {...register('categoryId', { required: 'Category is required' })}
            >
              <option value="">Select a category</option>
              {categories?.map((category) => (
                <option key={category.id} value={category.id}>
                  {category.name}
                </option>
              ))}
            </select>
            {errors.categoryId && (
              <div id="category-error" className="field__error">
                {errors.categoryId.message}
              </div>
            )}
          </div>

          <div className="field span-all">
            <SubcategorySelector
              categoryId={selectedCategoryId}
              value={watch('subcategoryId') || ''}
              onChange={(val) =>
                setValue('subcategoryId', val || undefined, {
                  shouldValidate: !!errors.subcategoryId,
                })
              }
              disabled={categoriesLoading}
              label="Subcategory *"
              placeholder="Select a subcategory"
            />
            {errors.subcategoryId && (
              <div className="field__error" role="alert">
                {errors.subcategoryId.message}
              </div>
            )}
          </div>

          <div className="field span-all">
            <label htmlFor="description" className="field__label">
              Description <span className="text-over">*</span>
            </label>
            <textarea
              className="field__control"
              id="description"
              aria-invalid={!!errors.description}
              rows={2}
              placeholder="Merchant and what was bought"
              aria-label="Expense description"
              aria-required="true"
              maxLength={500}
              {...register('description', {
                required: 'Description is required',
                pattern: { value: /\S/, message: 'Description is required' },
              })}
            />
            {errors.description && (
              <div className="field__error" role="alert">
                {errors.description.message}
              </div>
            )}
            <div className="text-subtle" aria-live="polite">
              {descriptionLength} / 500 characters
            </div>
          </div>

          <div className="field span-all">
            <label className="field__label">
              Tags <span className="text-over">*</span>
            </label>
            <TagSelector
              tags={tags}
              selectedTagIds={selectedTagIds}
              onChange={setSelectedTagIds}
              onCreateTag={async (name) => {
                try {
                  const newTag = await createTag.mutateAsync({ name });
                  setSelectedTagIds([...selectedTagIds, newTag.id]);
                } catch {
                  // Error handled by mutation
                }
              }}
              placeholder="Add tags..."
              disabled={isSubmitting}
              isLoading={tagsLoading || createTag.isPending}
            />
            {tagsMissing && selectedTagIds.length === 0 && (
              <div className="field__error" role="alert">
                At least one tag is required
              </div>
            )}
          </div>

          {/* Tax Applicability Section */}
          <div className="field span-all">
            <div className="section">
              <label className="field__label">Tax Settings</label>
              <div className="checks">
                <div className="field">
                  <div className="check">
                    <input
                      type="checkbox"
                      id="gstApplicable"
                      aria-label="Apply GST (5%)"
                      {...register('gstApplicable')}
                    />
                    <label htmlFor="gstApplicable">
                      Apply GST <span className="text-subtle">(5%)</span>
                    </label>
                  </div>
                </div>
                <div className="field">
                  <div className="check">
                    <input
                      type="checkbox"
                      id="pstApplicable"
                      aria-label="Apply PST (7%)"
                      {...register('pstApplicable')}
                    />
                    <label htmlFor="pstApplicable">
                      Apply PST <span className="text-subtle">(7%)</span>
                    </label>
                  </div>
                </div>
              </div>
              {/* Tax Summary Display */}
              {(watchedGstApplicable || watchedPstApplicable) && subtotalForDisplay > 0 && (
                <dl className="inset tax-summary">
                  <dt>Subtotal:</dt>
                  <dd>${subtotalForDisplay.toFixed(2)}</dd>
                  {watchedGstApplicable && (
                    <>
                      <dt>GST (5%):</dt>
                      <dd>${gstAmountForDisplay.toFixed(2)}</dd>
                    </>
                  )}
                  {watchedPstApplicable && (
                    <>
                      <dt>PST (7%):</dt>
                      <dd>${pstAmountForDisplay.toFixed(2)}</dd>
                    </>
                  )}
                  <dt className="strong">Total with Tax:</dt>
                  <dd className="strong">${totalWithTaxForDisplay.toFixed(2)}</dd>
                </dl>
              )}
            </div>
          </div>

          {/* Line Items Section - For new expenses: inline form, for edit mode: manager component */}
          {!isEditMode && (
            <div className="field span-all">
              <HStack justify="between" vAlign="center" gap={2}>
                <button
                  type="button"
                  className="disclosure"
                  aria-expanded={showItems}
                  onClick={() => setShowItems(!showItems)}
                >
                  <i
                    className={`bi bi-${showItems ? 'chevron-down' : 'chevron-right'}`}
                    aria-hidden="true"
                  />
                  Line Items {items.length > 0 && `(${items.length})`}
                </button>
                {items.length > 0 && (
                  <small className="text-subtle">
                    Total: ${items.reduce((sum, i) => sum + i.amount, 0).toFixed(2)}
                  </small>
                )}
              </HStack>
              {showItems && (
                <VStack gap={2}>
                  <ExpenseItemForm
                    categories={categories || []}
                    onAddItem={(item) => setItems([...items, item])}
                    disabled={isSubmitting || categoriesLoading}
                    defaultCategoryId={selectedCategoryId}
                    defaultSubcategoryId={watch('subcategoryId') || undefined}
                    expenseAmount={watch('amount')}
                    currentItemsTotal={items.reduce((sum, i) => sum + i.amount, 0)}
                  />
                  <ExpenseItemList
                    items={items}
                    categories={categories || []}
                    onRemoveItem={(index) => setItems(items.filter((_, i) => i !== index))}
                    disabled={isSubmitting}
                  />
                </VStack>
              )}
            </div>
          )}

          {/* Line Items Section - Edit mode uses ExpenseItemsManager with API integration */}
          {isEditMode && expense && (
            <div className="field span-all">
              <button
                type="button"
                className="disclosure"
                onClick={() => setShowLineItemsPanel(!showLineItemsPanel)}
                aria-expanded={showLineItemsPanel}
                aria-controls="lineItemsPanel"
              >
                <i
                  className={`bi bi-chevron-${showLineItemsPanel ? 'down' : 'right'}`}
                  aria-hidden="true"
                />
                <span className="strong">Line Items</span>
              </button>
              {showLineItemsPanel && (
                <div id="lineItemsPanel">
                  <ExpenseItemsManager
                    expenseId={expense.id}
                    expenseAmount={expense.amount}
                    categories={categories || []}
                    defaultCategoryId={selectedCategoryId}
                    defaultSubcategoryId={watch('subcategoryId') || undefined}
                  />
                </div>
              )}
            </div>
          )}

          {!isEditMode && (
            <>
              <div className="field span-all">
                <div className="check">
                  <input
                    type="checkbox"

                    id="recurring"
                    checked={isRecurring}
                    onChange={(e) => setIsRecurring(e.target.checked)}
                  />
                  <label htmlFor="recurring">Recurring</label>
                </div>
              </div>

              {isRecurring && (
                <>
                  <div className="field">
                    <label htmlFor="recurrenceFrequency" className="field__label">
                      Frequency <span className="text-over">*</span>
                    </label>
                    <select
                      className="field__control"
                      id="recurrenceFrequency"
                      aria-label="Recurrence frequency"
                      {...register('recurrenceFrequency', {
                        required: isRecurring ? 'Frequency is required' : false,
                      })}
                    >
                      <option value="">Select frequency</option>
                      <option value="weekly">Weekly</option>
                      <option value="biweekly">Bi-weekly</option>
                      <option value="monthly">Monthly</option>
                      <option value="quarterly">Quarterly</option>
                      <option value="yearly">Yearly</option>
                    </select>
                    {errors.recurrenceFrequency && (
                      <div className="field__error">{errors.recurrenceFrequency.message}</div>
                    )}
                  </div>

                  <div className="field">
                    <label htmlFor="numberOfRecurrences" className="field__label">
                      Number of Recurrences <span className="text-over">*</span>
                    </label>
                    <input
                      type="number"
                      className="field__control"
                      id="numberOfRecurrences"
                      placeholder="e.g., 12"
                      min="1"
                      max="365"
                      aria-label="Number of recurrences"
                      {...register('numberOfRecurrences', {
                        required: isRecurring ? 'Number of recurrences is required' : false,
                        min: { value: 1, message: 'Must be at least 1' },
                        max: { value: 365, message: 'Cannot exceed 365' },
                        valueAsNumber: true,
                      })}
                    />
                    {errors.numberOfRecurrences && (
                      <div className="field__error">{errors.numberOfRecurrences.message}</div>
                    )}
                  </div>
                </>
              )}
            </>
          )}

          <div className="field span-all">
            <HStack gap={2} wrap="wrap">
              <Button
                type="submit"
                variant="primary"
                isLoading={isSubmitting}
                isDisabled={isSubmitting || categoriesLoading}
                label={
                  isSubmitting
                    ? isEditMode
                      ? 'Updating...'
                      : 'Adding...'
                    : isEditMode
                      ? 'Update Expense'
                      : 'Add Expense'
                }
              />
              <Button
                variant="secondary"
                label={isEditMode ? 'Cancel' : 'Clear'}
                isDisabled={isSubmitting}
                onClick={handleCancel}
              />
            </HStack>
          </div>
        </div>
      </form>

      {/* Attachments Section - Collapsible, always collapsed by default */}
      <div className="section">
        <button
          type="button"
          className="disclosure"
          onClick={() => setShowAttachmentsPanel(!showAttachmentsPanel)}
          aria-expanded={showAttachmentsPanel}
          aria-controls="attachmentsPanel"
        >
          <i
            className={`bi bi-chevron-${showAttachmentsPanel ? 'down' : 'right'}`}
            aria-hidden="true"
          />
          <span className="strong">Attachments</span>
          {attachments.length > 0 && <Badge label={String(attachments.length)} />}
        </button>

        {showAttachmentsPanel && (
          <div id="attachmentsPanel">
            <div aria-live="polite">
              {driveConnected ? (
                <HStack gap={2} vAlign="center">
                  <Badge variant="success" label="Drive Connected" />
                  <Button
                    label="Disconnect"
                    variant="secondary"
                    size="sm"
                    isDisabled={driveConnecting}
                    onClick={() => revokeDrive()}
                  />
                </HStack>
              ) : (
                <HStack gap={2} vAlign="center" wrap="wrap">
                  <Badge label="Drive Not Connected" />
                  <Button
                    label={driveConnecting ? 'Connecting...' : 'Connect Google Drive'}
                    variant="secondary"
                    size="sm"
                    isDisabled={driveConnecting}
                    onClick={() => beginDriveConnect()}
                  />
                  {driveError && (
                    <small className="text-over" role="alert">
                      {driveError}
                    </small>
                  )}
                </HStack>
              )}
            </div>
            {!savedExpenseId && (
              <Banner status="info" title="Save the expense first to enable attachments." />
            )}
            <UploadWidget
              recordType="expense"
              recordId={savedExpenseId || undefined}
              getOrCreateRecordId={async () => {
                // Attempt to create the expense if not yet saved using current form values
                const values = getValues();
                if (
                  !savedExpenseId &&
                  (!values.amount ||
                    !values.date ||
                    !values.categoryId ||
                    !values.subcategoryId ||
                    !values.description?.trim() ||
                    selectedTagIds.length === 0)
                ) {
                  throw new Error('Fill in all required fields before adding attachments');
                }
                if (!savedExpenseId) {
                  const submitData = {
                    ...values,
                    recurring: isRecurring,
                    recurrenceFrequency: isRecurring ? values.recurrenceFrequency : undefined,
                    numberOfRecurrences: isRecurring ? values.numberOfRecurrences : undefined,
                    tagIds: selectedTagIds,
                  } as CreateExpenseInput;
                  const result = await createExpense.mutateAsync(submitData);
                  setSavedExpenseId(result.id);
                  // Newly created -> fetch attachments (will be empty but sets baseline)
                  void fetchAttachments();
                  return result.id;
                }
                return savedExpenseId;
              }}
              onUploadComplete={() => {
                // Refresh list after successful uploads
                void fetchAttachments();
              }}
            />
            {savedExpenseId && (
              <VStack gap={2}>
                {attachmentsLoading && <Spinner size="sm" label="Loading attachments..." />}
                {attachmentsError && (
                  <Banner role="alert" status="error" title={attachmentsError} />
                )}
                {!attachmentsLoading && !attachmentsError && (
                  <AttachmentList
                    attachments={attachments}
                    onRefresh={() => fetchAttachments()}
                    showActions
                  />
                )}
              </VStack>
            )}
          </div>
        )}
      </div>
    </VStack>
  );
}
