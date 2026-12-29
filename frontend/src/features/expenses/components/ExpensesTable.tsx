import { Badge } from '@astryxdesign/core/Badge';
import { Pill } from '@/components/ui/Pill';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Pagination } from '@astryxdesign/core/Pagination';
import { Spinner } from '@astryxdesign/core/Spinner';
import { useState, useMemo, useCallback, useEffect } from 'react';
import {
  useTable,
  tableFeatures,
  rowSortingFeature,
  rowPaginationFeature,
  createColumnHelper,
  type SortingState,
  type PaginationState,
} from '@tanstack/react-table';
import { useExpenses } from '../api/expenseApi';
import { useCategories } from '../api/categoryApi';
import { useSubcategories } from '../api/subcategoryApi';
import { useTags } from '../api/tagApi';
import { toYYYYMMDD } from '@/services/date';
import type { ExpenseListQuery, Expense } from '../types/expense.types';
import DeleteConfirmModal from './DeleteConfirmModal';
import { useDeleteExpense } from '../api/expenseApi';
import { TagBadge, TagFilterSelect } from '@/components/tags';

interface ExpensesTableProps {
  filters?: Omit<ExpenseListQuery, 'page' | 'pageSize'>;
  onEdit?: (expense: Expense) => void;
  onFilterChange?: (filters: Omit<ExpenseListQuery, 'page' | 'pageSize'>) => void;
}

const features = tableFeatures({ rowSortingFeature, rowPaginationFeature });
const columnHelper = createColumnHelper<typeof features, Expense>();

export default function ExpensesTable({
  filters = {},
  onEdit,
  onFilterChange,
}: ExpensesTableProps) {
  // Calculate default date range (current month start to today)
  const getDefaultStartDate = () => {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-01`;
  };

  const getDefaultEndDate = () => {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  };

  // Default sort: Amount (highest first), then Date (newest first)
  const [sorting, setSorting] = useState<SortingState>([
    { id: 'amount', desc: true },
    { id: 'date', desc: true },
  ]);
  const [pagination, setPagination] = useState<PaginationState>({
    pageIndex: 0,
    pageSize: 10,
  });
  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const [expenseToDelete, setExpenseToDelete] = useState<Expense | null>(null);

  // Local state for debounced item name input
  const itemNameFromFilters = filters.itemName ?? '';
  const [itemNameInput, setItemNameInput] = useState(itemNameFromFilters);

  // Fetch categories and subcategories for filter dropdowns
  const { data: categories } = useCategories();
  const { data: subcategories } = useSubcategories(filters.categoryId || undefined);
  // Expenses carry only the subcategory name; the colour comes from this list.
  const subcategoryColors = useMemo(
    () => new Map((subcategories || []).map((s) => [s.id, s.colorCode])),
    [subcategories],
  );
  const { data: allTags = [] } = useTags();

  // Sync local item name state when parent filters change (e.g., clear)
  const [prevItemName, setPrevItemName] = useState(itemNameFromFilters);
  if (itemNameFromFilters !== prevItemName) {
    setPrevItemName(itemNameFromFilters);
    setItemNameInput(itemNameFromFilters);
  }

  // Debounce item name filter
  useEffect(() => {
    const timer = setTimeout(() => {
      if (itemNameInput !== itemNameFromFilters) {
        onFilterChange?.({
          ...filters,
          itemName: itemNameInput || undefined,
        });
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [itemNameInput, itemNameFromFilters, filters, onFilterChange]);

  // Reset pagination to page 0 when filters change
  const filterKey = JSON.stringify(filters);
  const [prevFilterKey, setPrevFilterKey] = useState(filterKey);
  if (filterKey !== prevFilterKey) {
    setPagination((prev) => ({ ...prev, pageIndex: 0 }));
    setPrevFilterKey(filterKey);
  }

  // Build sortBy and sortOrder arrays from TanStack sorting state
  const sortByArr = sorting.map((s) => s.id);
  const sortOrderArr = sorting.map((s) => (s.desc ? 'desc' : 'asc')) as ('asc' | 'desc')[];

  const queryParams = useMemo(() => {
    return {
      ...filters,
      page: pagination.pageIndex + 1,
      pageSize: pagination.pageSize,
      sortOrder: sortOrderArr.length > 0 ? sortOrderArr : (['desc'] as ('asc' | 'desc')[]),
      sortBy: sortByArr.length > 0 ? sortByArr : ['amount'],
    };
  }, [filters, pagination.pageIndex, pagination.pageSize, sortByArr, sortOrderArr]);

  const { data, isLoading, error } = useExpenses(queryParams);

  const deleteExpense = useDeleteExpense();

  const handleEdit = useCallback(
    (expense: Expense) => {
      onEdit?.(expense);
    },
    [onEdit],
  );

  const handleDeleteClick = useCallback((expense: Expense) => {
    setExpenseToDelete(expense);
    setDeleteModalOpen(true);
  }, []);

  const handleDeleteConfirm = useCallback(async () => {
    if (expenseToDelete) {
      await deleteExpense.mutateAsync(expenseToDelete.id);
      setDeleteModalOpen(false);
      setExpenseToDelete(null);
    }
  }, [expenseToDelete, deleteExpense]);

  const handleDeleteCancel = useCallback(() => {
    setDeleteModalOpen(false);
    setExpenseToDelete(null);
  }, []);

  const handleCategoryFilter = useCallback(
    (categoryId: string) => {
      if (!onFilterChange) return;
      const isSame = filters.categoryId === categoryId;
      onFilterChange({
        ...filters,
        categoryId: isSame ? undefined : categoryId,
        subcategoryId: undefined, // clear subcategory when category changes or toggles off
      });
    },
    [filters, onFilterChange],
  );

  const handleSubcategoryFilter = useCallback(
    (subcategoryId: string, parentCategoryId: string | undefined) => {
      if (!onFilterChange) return;
      const isSame = filters.subcategoryId === subcategoryId;
      onFilterChange({
        ...filters,
        categoryId: parentCategoryId || filters.categoryId,
        subcategoryId: isSame ? undefined : subcategoryId,
      });
    },
    [filters, onFilterChange],
  );

  // Inline filter handlers
  const handleCategorySelectChange = useCallback(
    (e: React.ChangeEvent<HTMLSelectElement>) => {
      const value = e.target.value;
      onFilterChange?.({
        ...filters,
        categoryId: value || undefined,
        subcategoryId: undefined,
      });
    },
    [filters, onFilterChange],
  );

  const handleSubcategorySelectChange = useCallback(
    (e: React.ChangeEvent<HTMLSelectElement>) => {
      const value = e.target.value;
      onFilterChange?.({
        ...filters,
        subcategoryId: value || undefined,
      });
    },
    [filters, onFilterChange],
  );

  const mobileSortValue =
    sorting[0]?.id === 'date'
      ? sorting[0].desc
        ? 'date-desc'
        : 'date-asc'
      : sorting[0]?.desc === false
        ? 'amount-asc'
        : 'amount-desc';

  const handleMobileSortChange = useCallback((event: React.ChangeEvent<HTMLSelectElement>) => {
    const [sortBy, sortOrder] = event.target.value.split('-') as [
      'amount' | 'date',
      'asc' | 'desc',
    ];
    const desc = sortOrder === 'desc';

    setSorting(
      sortBy === 'date'
        ? [
            { id: 'date', desc },
            { id: 'amount', desc: true },
          ]
        : [
            { id: 'amount', desc },
            { id: 'date', desc: true },
          ],
    );
    setPagination((current) => ({ ...current, pageIndex: 0 }));
  }, []);

  const handleTagFilter = useCallback(
    (tagId: string) => {
      if (!onFilterChange) return;
      const currentTagIds = filters.tagIds || [];
      const isActive = currentTagIds.includes(tagId);
      onFilterChange({
        ...filters,
        tagIds: isActive ? currentTagIds.filter((id) => id !== tagId) : [...currentTagIds, tagId],
      });
    },
    [filters, onFilterChange],
  );

  const handleTagFilterChange = useCallback(
    (tagIds: string[]) => {
      onFilterChange?.({
        ...filters,
        tagIds: tagIds.length > 0 ? tagIds : undefined,
      });
    },
    [filters, onFilterChange],
  );

  const handleExcludeTagChange = useCallback(
    (excludeTagIds: string[]) => {
      onFilterChange?.({
        ...filters,
        excludeTagIds: excludeTagIds.length > 0 ? excludeTagIds : undefined,
      });
    },
    [filters, onFilterChange],
  );

  const handleStartDateChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const value = e.target.value;
      onFilterChange?.({
        ...filters,
        startDate: value || undefined,
        filterYear: undefined,
        filterMonth: undefined,
      });
    },
    [filters, onFilterChange],
  );

  const handleEndDateChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const value = e.target.value;
      onFilterChange?.({
        ...filters,
        endDate: value || undefined,
        filterYear: undefined,
        filterMonth: undefined,
      });
    },
    [filters, onFilterChange],
  );

  const handleClearFilters = useCallback(() => {
    setItemNameInput('');
    // Reset to default date range (current month) instead of empty
    onFilterChange?.({
      startDate: getDefaultStartDate(),
      endDate: getDefaultEndDate(),
    });
  }, [onFilterChange]);

  // Check if filters differ from defaults (to show/hide clear button)
  const hasActiveFilters =
    filters.categoryId ||
    filters.subcategoryId ||
    filters.filterYear ||
    filters.filterMonth ||
    (filters.startDate && filters.startDate !== getDefaultStartDate()) ||
    (filters.endDate && filters.endDate !== getDefaultEndDate()) ||
    filters.itemName ||
    (filters.tagIds && filters.tagIds.length > 0) ||
    (filters.excludeTagIds && filters.excludeTagIds.length > 0);

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor('date', {
          header: 'Date',
          cell: (info) => {
            const dateValue = info.getValue();
            return <span className="nowrap">{toYYYYMMDD(dateValue as string | Date)}</span>;
          },
        }),
        columnHelper.accessor('amount', {
          header: 'Amount',
          cell: (info) => <span className="strong nowrap">${info.getValue().toFixed(2)}</span>,
        }),
        columnHelper.accessor((row) => row.category?.name, {
          id: 'category',
          header: 'Category',
          cell: ({ row }) => {
            const category = row.original.category;
            const categoryName = category?.name || 'N/A';
            const colorCode = category?.colorCode;
            const bgColor = colorCode || '#6c757d'; // default gray
            const rawIcon = (category?.icon || '').trim();

            const renderIcon = () => {
              if (!rawIcon) return null;
              // URL image
              if (/^https?:\/\//.test(rawIcon)) {
                return <img src={rawIcon} alt="icon" className="icon-sm" />;
              }
              // Bootstrap Icons class name e.g. 'bi-bank'
              if (/^bi-[a-z0-9-]+$/i.test(rawIcon)) {
                return <i className={`bi ${rawIcon}`} aria-hidden="true" />;
              }
              // Use DOM decoding for any HTML entity
              if (rawIcon.startsWith('&')) {
                const textarea = document.createElement('textarea');
                textarea.innerHTML = rawIcon.endsWith(';') ? rawIcon : rawIcon + ';';
                const decoded = textarea.value;
                // If it looks like private use (Fxxx), apply bootstrap-icons font
                const codePoint = decoded.codePointAt(0) || 0;
                const isPrivateUse = codePoint >= 0xe000 && codePoint <= 0xf8ff;
                return (
                  <span
                    className="icon-glyph"
                    style={isPrivateUse ? { fontFamily: 'bootstrap-icons' } : undefined}
                  >
                    {decoded}
                  </span>
                );
              }
              // Otherwise assume already a visible character / emoji / short text
              return rawIcon;
            };

            if (!category) {
              return <Badge label={categoryName} />;
            }
            const active = filters.categoryId === category.id;
            return (
              <Pill
                label={categoryName}
                color={bgColor}
                size="sm"
                icon={
                  rawIcon ? <span className="category-badge-icon">{renderIcon()}</span> : undefined
                }
                className="category-badge"
                isActive={active}
                title={active ? 'Clear category filter' : `Filter by ${categoryName}`}
                onClick={() => handleCategoryFilter(category.id)}
              />
            );
          },
        }),
        columnHelper.accessor((row) => row.subcategory?.name, {
          id: 'subcategory',
          header: 'Subcategory',
          cell: ({ row }) => {
            const subcategory = row.original.subcategory;
            const subcategoryName = subcategory?.name || '-';
            if (!subcategory) return subcategoryName;
            const colorCode =
              subcategoryColors.get(subcategory.id) || row.original.category?.colorCode;
            const bgColor = colorCode || '#6c757d';
            const active = filters.subcategoryId === subcategory.id;
            return (
              <Pill
                label={subcategoryName}
                color={bgColor}
                size="sm"
                className="category-badge"
                isActive={active}
                title={active ? 'Clear subcategory filter' : `Filter by ${subcategoryName}`}
                onClick={() => handleSubcategoryFilter(subcategory.id, row.original.category?.id)}
              />
            );
          },
        }),
        columnHelper.accessor('description', {
          header: 'Description',
          cell: (info) => {
            const desc = info.getValue() || '-';
            return (
              <span className="truncate description-cell" title={desc}>
                {desc}
              </span>
            );
          },
        }),
        columnHelper.accessor('attachmentCount', {
          header: 'Att',
          cell: (info) => {
            const count = info.getValue() as number | undefined;
            return (
              <span className="nowrap text-subtle" title="Active attachments">
                <i className="bi bi-paperclip" aria-hidden="true" /> {count || 0}
              </span>
            );
          },
        }),
        columnHelper.accessor((row) => row.itemCount ?? row.items?.length ?? 0, {
          id: 'itemCount',
          header: 'Items',
          cell: ({ row }) => {
            // Use itemCount from API or fall back to items array length
            const count = row.original.itemCount ?? row.original.items?.length ?? 0;
            if (count === 0) {
              return <span className="text-subtle">-</span>;
            }
            return (
              <span className="nowrap" title={`${count} line item(s)`}>
                <i className="bi bi-list-ul" aria-hidden="true" /> {count}
              </span>
            );
          },
        }),
        columnHelper.accessor((row) => row.tags || [], {
          id: 'tags',
          header: 'Tags',
          cell: ({ row }) => {
            const tags = row.original.tags || [];
            if (tags.length === 0) {
              return <span className="text-subtle">-</span>;
            }
            return (
              <div className="tag-list">
                {tags.map((tag) => (
                  <TagBadge
                    key={tag.id}
                    tag={tag}
                    size="sm"
                    onClick={() => handleTagFilter(tag.id)}
                  />
                ))}
              </div>
            );
          },
        }),
        columnHelper.display({
          id: 'actions',
          header: 'Actions',
          cell: ({ row }) => (
            <Button
              label={`Delete expense from ${row.original.date}`}
              tooltip="Delete expense"
              variant="ghost"
              size="sm"
              isIconOnly
              icon={<i className="bi bi-trash" aria-hidden="true" />}
              onClick={(e) => {
                e.stopPropagation();
                handleDeleteClick(row.original);
              }}
            />
          ),
        }),
      ]),
    [
      handleDeleteClick,
      handleCategoryFilter,
      handleSubcategoryFilter,
      handleTagFilter,
      filters.categoryId,
      filters.subcategoryId,
      subcategoryColors,
    ],
  );

  const table = useTable({
    features,
    data: data?.data || [],
    columns,
    onSortingChange: setSorting,
    onPaginationChange: setPagination,
    manualPagination: true,
    manualSorting: true,
    pageCount: data?.pagination.totalPages || 0,
    state: {
      sorting,
      pagination,
    },
  });

  // Get current filter values or defaults
  const startDateValue = filters.startDate ?? getDefaultStartDate();
  const endDateValue = filters.endDate ?? getDefaultEndDate();

  // Render inline filter row
  const renderFilterRow = () => (
    <tr className="table-filter-row">
      {/* Date filter: Start and End date pickers */}
      <th>
        <div className="date-pair">
          <input
            type="date"
            className="field__control"
            value={startDateValue}
            onChange={handleStartDateChange}
            aria-label="Start date"
            title="Start date"
          />
          <span className="text-subtle">-</span>
          <input
            type="date"
            className="field__control"
            value={endDateValue}
            onChange={handleEndDateChange}
            aria-label="End date"
            title="End date"
          />
        </div>
      </th>
      {/* Amount: no filter */}
      <th>
        <span className="text-subtle">—</span>
      </th>
      {/* Category filter */}
      <th>
        <select
          className="field__control"
          value={filters.categoryId || ''}
          onChange={handleCategorySelectChange}
          aria-label="Filter by category"
        >
          <option value="">All</option>
          {categories?.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
      </th>
      {/* Subcategory filter */}
      <th>
        <select
          className="field__control"
          value={filters.subcategoryId || ''}
          onChange={handleSubcategorySelectChange}
          disabled={!filters.categoryId}
          aria-label="Filter by subcategory"
        >
          <option value="">All</option>
          {(subcategories || [])
            .filter((s) => s.categoryId === filters.categoryId)
            .map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
        </select>
      </th>
      {/* Description column: no filter */}
      <th>
        <span className="text-subtle">—</span>
      </th>
      {/* Att column: no filter */}
      <th>
        <span className="text-subtle">—</span>
      </th>
      {/* Items column: Item name filter */}
      <th>
        <input
          type="text"
          className="field__control"
          placeholder="Search..."
          value={itemNameInput}
          onChange={(e) => setItemNameInput(e.target.value)}
          aria-label="Filter by item name"
        />
      </th>
      {/* Tags column: Tag filter */}
      <th className="filter-cell-overflow">
        <TagFilterSelect
          tags={allTags}
          selectedTagIds={filters.tagIds || []}
          onChange={handleTagFilterChange}
          placeholder="Filter by tag..."
          label="Filter by tag"
        />
        <TagFilterSelect
          tags={allTags}
          selectedTagIds={filters.excludeTagIds || []}
          onChange={handleExcludeTagChange}
          placeholder="Exclude tag..."
          label="Exclude tags"
        />
      </th>
      {/* Actions: Clear button */}
      <th className="center">
        {hasActiveFilters && (
          <Button
            label="Clear all filters"
            tooltip="Clear all filters"
            variant="ghost"
            size="sm"
            isIconOnly
            icon={<i className="bi bi-x-circle" aria-hidden="true" />}
            onClick={handleClearFilters}
          />
        )}
      </th>
    </tr>
  );

  // Kept here: the list, and the fold with it, is replaced while a filter loads.
  const [filtersOpen, setFiltersOpen] = useState(
    () => !!window.matchMedia?.('(min-width: 48rem)').matches,
  );
  const activeFilterCount = [
    filters.categoryId,
    filters.subcategoryId,
    // The current month is the starting view, not a filter the user turned on.
    filters.startDate !== getDefaultStartDate() || filters.endDate !== getDefaultEndDate(),
    filters.itemName,
    filters.tagIds?.length,
    filters.excludeTagIds?.length,
  ].filter(Boolean).length;

  const renderMobileFilters = () => (
    <section className="expenses-mobile-filters table-narrow" aria-label="Expense filters">
      {/* Folded on a phone, so the expenses start on the first screen. */}
      <details
        className="filters-fold"
        open={filtersOpen}
        onToggle={(event) => setFiltersOpen(event.currentTarget.open)}
      >
        <summary>{activeFilterCount ? `Filters (${activeFilterCount} on)` : 'Filters'}</summary>
        <div className="filter-grid">
          <div className="field">
            <label className="field__label" htmlFor="mobile-start-date">
              From
            </label>
            <input
              type="date"
              id="mobile-start-date"
              className="field__control"
              value={startDateValue}
              onChange={handleStartDateChange}
            />
          </div>
          <div className="field">
            <label className="field__label" htmlFor="mobile-end-date">
              To
            </label>
            <input
              type="date"
              id="mobile-end-date"
              className="field__control"
              value={endDateValue}
              onChange={handleEndDateChange}
            />
          </div>
          <div className="field">
            <label className="field__label" htmlFor="mobile-expense-sort">
              Sort
            </label>
            <select
              id="mobile-expense-sort"
              className="field__control"
              value={mobileSortValue}
              onChange={handleMobileSortChange}
            >
              <option value="amount-desc">Amount: high to low</option>
              <option value="amount-asc">Amount: low to high</option>
              <option value="date-desc">Date: newest first</option>
              <option value="date-asc">Date: oldest first</option>
            </select>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="mobile-category-filter">
              Category
            </label>
            <select
              id="mobile-category-filter"
              className="field__control"
              value={filters.categoryId || ''}
              onChange={handleCategorySelectChange}
            >
              <option value="">All categories</option>
              {categories?.map((category) => (
                <option key={category.id} value={category.id}>
                  {category.name}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="mobile-subcategory-filter">
              Subcategory
            </label>
            <select
              id="mobile-subcategory-filter"
              className="field__control"
              value={filters.subcategoryId || ''}
              onChange={handleSubcategorySelectChange}
              disabled={!filters.categoryId}
            >
              <option value="">All subcategories</option>
              {(subcategories || [])
                .filter((subcategory) => subcategory.categoryId === filters.categoryId)
                .map((subcategory) => (
                  <option key={subcategory.id} value={subcategory.id}>
                    {subcategory.name}
                  </option>
                ))}
            </select>
          </div>
          <div className="field span-all">
            <label className="field__label" htmlFor="mobile-item-name-filter">
              Item name
            </label>
            <input
              type="text"
              id="mobile-item-name-filter"
              className="field__control"
              placeholder="Search line items"
              value={itemNameInput}
              onChange={(event) => setItemNameInput(event.target.value)}
            />
          </div>
          <div className="field span-all">
            <label className="field__label">Tags</label>
            <TagFilterSelect
              tags={allTags}
              selectedTagIds={filters.tagIds || []}
              onChange={handleTagFilterChange}
              placeholder="Filter by tag..."
              label="Filter by tag"
            />
          </div>
          <div className="field span-all">
            <label className="field__label">Exclude tags</label>
            <TagFilterSelect
              tags={allTags}
              selectedTagIds={filters.excludeTagIds || []}
              onChange={handleExcludeTagChange}
              placeholder="Exclude tag..."
              label="Exclude tags"
            />
          </div>
        </div>
      </details>
      {hasActiveFilters && (
        <div className="filters-clear">
          <Button
            label="Clear filters"
            variant="secondary"
            size="sm"
            onClick={handleClearFilters}
          />
        </div>
      )}
    </section>
  );

  const renderMobileExpenseList = () => (
    <div className="expenses-mobile-list">
      {(data?.data || []).map((expense) => {
        const category = expense.category;
        const subcategory = expense.subcategory;
        const itemCount = expense.itemCount ?? expense.items?.length ?? 0;
        const tags = expense.tags || [];

        return (
          <article className="expense-mobile-row" key={expense.id}>
            <div className="expense-mobile-row__header row-between">
              <span className="nowrap">{toYYYYMMDD(expense.date)}</span>
              <strong className="nowrap">${expense.amount.toFixed(2)}</strong>
            </div>

            <div className="expense-mobile-row__details chip-row">
              {category ? (
                <Pill
                  label={category.name}
                  color={category.colorCode}
                  size="sm"
                  className="category-badge"
                  isActive={filters.categoryId === category.id}
                  title={
                    filters.categoryId === category.id
                      ? 'Clear category filter'
                      : `Filter by ${category.name}`
                  }
                  onClick={() => handleCategoryFilter(category.id)}
                />
              ) : (
                <Badge label="Uncategorized" />
              )}
              {subcategory && (
                <Pill
                  label={subcategory.name}
                  color={subcategoryColors.get(subcategory.id) || category?.colorCode}
                  size="sm"
                  className="category-badge"
                  isActive={filters.subcategoryId === subcategory.id}
                  title={
                    filters.subcategoryId === subcategory.id
                      ? 'Clear subcategory filter'
                      : `Filter by ${subcategory.name}`
                  }
                  onClick={() => handleSubcategoryFilter(subcategory.id, category?.id)}
                />
              )}
              {itemCount > 0 && (
                <span title={`${itemCount} line item(s)`}>
                  <i className="bi bi-list-ul" aria-hidden="true" /> {itemCount}
                </span>
              )}
              {(expense.attachmentCount || 0) > 0 && (
                <span title="Active attachments">
                  <i className="bi bi-paperclip" aria-hidden="true" /> {expense.attachmentCount}
                </span>
              )}
            </div>

            {expense.description && (
              <p className="expense-mobile-row__description text-subtle">{expense.description}</p>
            )}

            <div className="chip-row">
              {tags.map((tag) => (
                <TagBadge
                  key={tag.id}
                  tag={tag}
                  size="sm"
                  isActive={filters.tagIds?.includes(tag.id)}
                  onClick={() => handleTagFilter(tag.id)}
                />
              ))}
              <div className="expense-mobile-row__actions push-end">
                <Button
                  label={`Edit expense from ${toYYYYMMDD(expense.date)}`}
                  tooltip="Edit expense"
                  variant="secondary"
                  size="sm"
                  isIconOnly
                  icon={<i className="bi bi-pencil" aria-hidden="true" />}
                  onClick={() => handleEdit(expense)}
                />
                <Button
                  label={`Delete expense from ${toYYYYMMDD(expense.date)}`}
                  tooltip="Delete expense"
                  variant="secondary"
                  size="sm"
                  isIconOnly
                  icon={<i className="bi bi-trash" aria-hidden="true" />}
                  onClick={() => handleDeleteClick(expense)}
                />
              </div>
            </div>
          </article>
        );
      })}
    </div>
  );

  if (isLoading) return <Spinner label="Loading expenses..." />;

  if (error) {
    return (
      <Banner
        status="error"
        title="Error Loading Expenses"
        description={(error as Error).message || 'Failed to load expenses'}
      />
    );
  }

  return (
    <>
      <Card padding={0}>
        <div className="table-totals">
          <span>
            Total Amount:{' '}
            <strong className="figure">
              $
              {data?.summary?.totalAmount?.toLocaleString('en-US', {
                minimumFractionDigits: 2,
                maximumFractionDigits: 2,
              }) || '0.00'}
            </strong>
          </span>
          <span className="text-subtle">
            Count: <strong>{data?.pagination.total || 0}</strong>
          </span>
        </div>
        <div>
          {renderMobileFilters()}
          <div className="table-narrow">
            {data?.data.length ? (
              renderMobileExpenseList()
            ) : (
              <EmptyState
                isCompact
                headingLevel={3}
                title="No expenses found"
                description={
                  hasActiveFilters
                    ? 'Try adjusting your filters or clear them to see all expenses.'
                    : 'Start by adding your first expense above.'
                }
              />
            )}
          </div>
          <div className="scroll-x table-wide">
            <table className="data-table expenses-table">
              <thead>
                {table.getHeaderGroups().map((headerGroup) => (
                  <tr key={headerGroup.id}>
                    {headerGroup.headers.map((header) => (
                      <th key={header.id} className="no-select">
                        {header.isPlaceholder ? null : (
                          <div
                            {...{
                              className: header.column.getCanSort() ? 'sort-header' : '',
                              onClick: header.column.getToggleSortingHandler(),
                            }}
                          >
                            <table.FlexRender header={header} />
                            {header.column.getCanSort() && (
                              <span>
                                {{
                                  asc: '↑',
                                  desc: '↓',
                                }[header.column.getIsSorted() as string] ?? '↕'}
                              </span>
                            )}
                          </div>
                        )}
                      </th>
                    ))}
                  </tr>
                ))}
                {/* Inline filter row */}
                {renderFilterRow()}
              </thead>
              <tbody>
                {!data || data.data.length === 0 ? (
                  <tr>
                    <td colSpan={9}>
                      <EmptyState
                        isCompact
                        headingLevel={3}
                        title="No expenses found"
                        description={
                          hasActiveFilters
                            ? 'Try adjusting your filters or clear them to see all expenses.'
                            : 'Start by adding your first expense above.'
                        }
                      />
                    </td>
                  </tr>
                ) : (
                  table.getRowModel().rows.map((row) => (
                    <tr
                      key={row.id}
                      onClick={(e) => {
                        // Avoid triggering edit when clicking filter badges or tag badges
                        const target = e.target as HTMLElement;
                        if (
                          target.closest('button') ||
                          target.closest('.tag-badge') ||
                          target.closest('.category-badge')
                        )
                          return;
                        handleEdit(row.original);
                      }}
                      className="table-row-clickable cursor-pointer"
                      aria-label={`Edit expense from ${row.original.date}`}
                    >
                      {row.getAllCells().map((cell) => (
                        <td key={cell.id}>
                          <table.FlexRender cell={cell} />
                        </td>
                      ))}
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          {/* Pagination */}
          {data && data.pagination.total > 0 && (
            <div className="table-pager">
              <div className="chip-row">
                <label htmlFor="pageSize" className="text-subtle">
                  Show:
                </label>
                <select
                  id="pageSize"
                  className="field__control page-size"
                  value={pagination.pageSize}
                  onChange={(e) => {
                    const newSize = Number(e.target.value);
                    setPagination({ pageIndex: 0, pageSize: newSize });
                  }}
                  aria-label="Select page size"
                >
                  <option value={5}>5</option>
                  <option value={10}>10</option>
                  <option value={15}>15</option>
                  <option value={20}>20</option>
                </select>
                <span className="text-subtle">
                  Showing {pagination.pageIndex * pagination.pageSize + 1} to{' '}
                  {Math.min(
                    (pagination.pageIndex + 1) * pagination.pageSize,
                    data.pagination.total,
                  )}{' '}
                  of {data.pagination.total}
                </span>
              </div>
              {table.getPageCount() > 1 && (
                <Pagination
                  label="Expense table pagination"
                  page={pagination.pageIndex + 1}
                  totalPages={table.getPageCount()}
                  onChange={(page) => table.setPageIndex(page - 1)}
                  size="sm"
                />
              )}
            </div>
          )}
        </div>
      </Card>

      <DeleteConfirmModal
        isOpen={deleteModalOpen}
        onConfirm={handleDeleteConfirm}
        onCancel={handleDeleteCancel}
        expenseAmount={expenseToDelete?.amount || 0}
        expenseDate={expenseToDelete?.date || ''}
      />
    </>
  );
}
