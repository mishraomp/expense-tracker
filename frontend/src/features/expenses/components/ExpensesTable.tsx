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
  const { data: allTags = [] } = useTags();

  // Sync local item name state when parent filters change (e.g., clear)
  useEffect(() => {
    setItemNameInput(itemNameFromFilters);
  }, [itemNameFromFilters]);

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
    (categoryId: string, e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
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
    (subcategoryId: string, parentCategoryId: string | undefined, e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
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
    (filters.tagIds && filters.tagIds.length > 0);

  const columns = useMemo(
    () =>
      columnHelper.columns([
        columnHelper.accessor('date', {
          header: 'Date',
          cell: (info) => {
            const dateValue = info.getValue();
            return <span className="text-nowrap">{toYYYYMMDD(dateValue as string | Date)}</span>;
          },
        }),
        columnHelper.accessor('amount', {
          header: 'Amount',
          cell: (info) => (
            <span className="text-danger text-nowrap">${info.getValue().toFixed(2)}</span>
          ),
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
                    className="d-inline-block lh-1"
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
              return <span className="badge bg-secondary">{categoryName}</span>;
            }
            const active = filters.categoryId === category.id;
            return (
              <button
                type="button"
                onClick={(e) => handleCategoryFilter(category.id, e)}
                className={`badge text-white d-inline-flex align-items-center gap-1 category-badge text-truncate ${active ? 'shadow-sm category-badge--active' : ''}`}
                style={{ backgroundColor: bgColor }}
                title={active ? 'Clear category filter' : `Filter by ${categoryName}`}
              >
                {rawIcon && <span className="me-1 category-badge-icon">{renderIcon()}</span>}
                <span className="text-truncate">{categoryName}</span>
                {active && <i className="bi bi-x ms-1" aria-label="Clear" />}
              </button>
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
            const colorCode = row.original.category?.colorCode;
            const bgColor = colorCode || '#6c757d';
            const active = filters.subcategoryId === subcategory.id;
            return (
              <button
                type="button"
                onClick={(e) =>
                  handleSubcategoryFilter(subcategory.id, row.original.category?.id, e)
                }
                className={`badge text-white category-badge badge-subcategory text-truncate ${active ? 'shadow-sm category-badge--active' : ''}`}
                style={{ backgroundColor: bgColor }}
                title={active ? 'Clear subcategory filter' : `Filter by ${subcategoryName}`}
              >
                <span className="text-truncate">{subcategoryName}</span>
                {active && <i className="bi bi-x ms-1" aria-label="Clear" />}
              </button>
            );
          },
        }),
        columnHelper.accessor('description', {
          header: 'Description',
          cell: (info) => {
            const desc = info.getValue() || '-';
            return (
              <span className="d-inline-block text-truncate mw-12" title={desc}>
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
              <span className="badge bg-light text-dark" title="Active attachments">
                <i className="bi bi-paperclip me-1" aria-hidden="true"></i>
                {count || 0}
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
              return <span className="text-muted">-</span>;
            }
            return (
              <span className="badge bg-info text-dark" title={`${count} line item(s)`}>
                <i className="bi bi-list-ul me-1" aria-hidden="true"></i>
                {count}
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
              return <span className="text-muted">-</span>;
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
            <button
              className="btn btn-sm btn-outline-danger"
              onClick={(e) => {
                e.stopPropagation();
                handleDeleteClick(row.original);
              }}
              aria-label={`Delete expense from ${row.original.date}`}
              title="Delete expense"
            >
              <i className="bi bi-trash"></i>
            </button>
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
    <tr className="table-filter-row bg-light">
      {/* Date filter: Start and End date pickers */}
      <th>
        <div className="d-flex gap-1 align-items-center">
          <input
            type="date"
            className="form-control form-control-sm"
            value={startDateValue}
            onChange={handleStartDateChange}
            aria-label="Start date"
            title="Start date"
          />
          <span className="text-muted">-</span>
          <input
            type="date"
            className="form-control form-control-sm"
            value={endDateValue}
            onChange={handleEndDateChange}
            aria-label="End date"
            title="End date"
          />
        </div>
      </th>
      {/* Amount: no filter */}
      <th>
        <span className="text-muted small">—</span>
      </th>
      {/* Category filter */}
      <th>
        <select
          className="form-select form-select-sm"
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
          className="form-select form-select-sm"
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
        <span className="text-muted small">—</span>
      </th>
      {/* Att column: no filter */}
      <th>
        <span className="text-muted small">—</span>
      </th>
      {/* Items column: Item name filter */}
      <th>
        <input
          type="text"
          className="form-control form-control-sm"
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
        />
      </th>
      {/* Actions: Clear button */}
      <th className="text-center">
        {hasActiveFilters && (
          <button
            className="btn btn-sm btn-outline-secondary"
            onClick={handleClearFilters}
            aria-label="Clear all filters"
            title="Clear all filters"
          >
            <i className="bi bi-x-circle"></i>
          </button>
        )}
      </th>
    </tr>
  );

  const renderMobileFilters = () => (
    <section className="expenses-mobile-filters d-xxl-none" aria-label="Expense filters">
      <div className="row g-2">
        <div className="col-6">
          <label className="form-label small mb-1" htmlFor="mobile-start-date">
            From
          </label>
          <input
            type="date"
            id="mobile-start-date"
            className="form-control form-control-sm"
            value={startDateValue}
            onChange={handleStartDateChange}
          />
        </div>
        <div className="col-6">
          <label className="form-label small mb-1" htmlFor="mobile-end-date">
            To
          </label>
          <input
            type="date"
            id="mobile-end-date"
            className="form-control form-control-sm"
            value={endDateValue}
            onChange={handleEndDateChange}
          />
        </div>
        <div className="col-12 col-sm-6">
          <label className="form-label small mb-1" htmlFor="mobile-expense-sort">
            Sort
          </label>
          <select
            id="mobile-expense-sort"
            className="form-select form-select-sm"
            value={mobileSortValue}
            onChange={handleMobileSortChange}
          >
            <option value="amount-desc">Amount: high to low</option>
            <option value="amount-asc">Amount: low to high</option>
            <option value="date-desc">Date: newest first</option>
            <option value="date-asc">Date: oldest first</option>
          </select>
        </div>
        <div className="col-12 col-sm-6">
          <label className="form-label small mb-1" htmlFor="mobile-category-filter">
            Category
          </label>
          <select
            id="mobile-category-filter"
            className="form-select form-select-sm"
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
        <div className="col-12 col-sm-6">
          <label className="form-label small mb-1" htmlFor="mobile-subcategory-filter">
            Subcategory
          </label>
          <select
            id="mobile-subcategory-filter"
            className="form-select form-select-sm"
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
        <div className="col-12">
          <label className="form-label small mb-1" htmlFor="mobile-item-name-filter">
            Item name
          </label>
          <input
            type="text"
            id="mobile-item-name-filter"
            className="form-control form-control-sm"
            placeholder="Search line items"
            value={itemNameInput}
            onChange={(event) => setItemNameInput(event.target.value)}
          />
        </div>
        <div className="col-12">
          <label className="form-label small mb-1">Tags</label>
          <TagFilterSelect
            tags={allTags}
            selectedTagIds={filters.tagIds || []}
            onChange={handleTagFilterChange}
            placeholder="Filter by tag..."
          />
        </div>
        {hasActiveFilters && (
          <div className="col-12">
            <button className="btn btn-outline-secondary btn-sm" onClick={handleClearFilters}>
              Clear filters
            </button>
          </div>
        )}
      </div>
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
            <div className="expense-mobile-row__header d-flex justify-content-between align-items-center gap-2">
              <span className="text-nowrap">{toYYYYMMDD(expense.date)}</span>
              <strong className="text-danger text-nowrap">${expense.amount.toFixed(2)}</strong>
            </div>

            <div className="expense-mobile-row__details d-flex flex-wrap align-items-center gap-2 mt-2">
              {category ? (
                <button
                  type="button"
                  className="badge text-white category-badge expenses-mobile-row__category"
                  style={{ backgroundColor: category.colorCode || '#6c757d' }}
                  onClick={(event) => handleCategoryFilter(category.id, event)}
                  title={`Filter by ${category.name}`}
                >
                  {category.name}
                </button>
              ) : (
                <span className="badge bg-secondary">Uncategorized</span>
              )}
              {subcategory && (
                <button
                  type="button"
                  className="badge text-white badge-subcategory expenses-mobile-row__category"
                  style={{ backgroundColor: category?.colorCode || '#6c757d' }}
                  onClick={(event) => handleSubcategoryFilter(subcategory.id, category?.id, event)}
                  title={`Filter by ${subcategory.name}`}
                >
                  {subcategory.name}
                </button>
              )}
              {itemCount > 0 && (
                <span className="badge bg-info text-dark" title={`${itemCount} line item(s)`}>
                  <i className="bi bi-list-ul me-1" aria-hidden="true"></i>
                  {itemCount}
                </span>
              )}
              {(expense.attachmentCount || 0) > 0 && (
                <span className="badge bg-light text-dark" title="Active attachments">
                  <i className="bi bi-paperclip me-1" aria-hidden="true"></i>
                  {expense.attachmentCount}
                </span>
              )}
            </div>

            {expense.description && (
              <p className="expense-mobile-row__description text-muted small mb-0 mt-2">
                {expense.description}
              </p>
            )}

            <div className="d-flex flex-wrap align-items-center gap-2 mt-2">
              {tags.map((tag) => (
                <TagBadge
                  key={tag.id}
                  tag={tag}
                  size="sm"
                  onClick={() => handleTagFilter(tag.id)}
                />
              ))}
              <div className="expense-mobile-row__actions d-flex gap-2 ms-auto">
                <button
                  type="button"
                  className="btn btn-outline-primary btn-sm"
                  onClick={() => handleEdit(expense)}
                  aria-label={`Edit expense from ${toYYYYMMDD(expense.date)}`}
                  title="Edit expense"
                >
                  <i className="bi bi-pencil" aria-hidden="true"></i>
                </button>
                <button
                  type="button"
                  className="btn btn-outline-danger btn-sm"
                  onClick={() => handleDeleteClick(expense)}
                  aria-label={`Delete expense from ${toYYYYMMDD(expense.date)}`}
                  title="Delete expense"
                >
                  <i className="bi bi-trash" aria-hidden="true"></i>
                </button>
              </div>
            </div>
          </article>
        );
      })}
    </div>
  );

  if (isLoading) {
    return (
      <div className="card">
        <div className="card-body text-center py-5">
          <div className="spinner-border text-primary" role="status">
            <span className="visually-hidden">Loading expenses...</span>
          </div>
          <p className="mt-3 mb-0">Loading expenses...</p>
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="card">
        <div className="card-body">
          <div className="alert alert-danger" role="alert">
            <h5 className="alert-heading">Error Loading Expenses</h5>
            <p className="mb-0">{(error as Error).message || 'Failed to load expenses'}</p>
          </div>
        </div>
      </div>
    );
  }

  return (
    <>
      <div className="card">
        <div className="card-header py-2 d-flex flex-wrap justify-content-between align-items-center gap-2">
          <h6 className="mb-0">Expenses</h6>
          <div className="d-flex flex-wrap justify-content-end align-items-center gap-2 gap-sm-3">
            <span className="text-muted small">
              Total Amount:{' '}
              <strong className="text-danger">
                $
                {data?.summary?.totalAmount?.toLocaleString('en-US', {
                  minimumFractionDigits: 2,
                  maximumFractionDigits: 2,
                }) || '0.00'}
              </strong>
            </span>
            <span className="text-muted small">
              Count: <strong>{data?.pagination.total || 0}</strong>
            </span>
          </div>
        </div>
        <div className="card-body p-0">
          {renderMobileFilters()}
          <div className="d-xxl-none">
            {data?.data.length ? (
              renderMobileExpenseList()
            ) : (
              <div className="text-center py-4">
                <h6 className="text-muted mb-1">No expenses found</h6>
                <p className="text-muted small mb-0">
                  {hasActiveFilters
                    ? 'Try adjusting your filters or clear them to see all expenses.'
                    : 'Start by adding your first expense above.'}
                </p>
              </div>
            )}
          </div>
          <div className="table-responsive d-none d-xxl-block">
            <table className="table table-hover table-sm mb-0 expenses-table">
              <thead>
                {table.getHeaderGroups().map((headerGroup) => (
                  <tr key={headerGroup.id}>
                    {headerGroup.headers.map((header) => (
                      <th key={header.id} className="user-select-none">
                        {header.isPlaceholder ? null : (
                          <div
                            {...{
                              className: header.column.getCanSort()
                                ? 'cursor-pointer d-flex align-items-center gap-1'
                                : '',
                              onClick: header.column.getToggleSortingHandler(),
                            }}
                          >
                            <table.FlexRender header={header} />
                            {header.column.getCanSort() && (
                              <span className="ms-1">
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
                    <td colSpan={9} className="text-center py-4">
                      <h6 className="text-muted mb-1">No expenses found</h6>
                      <p className="text-muted small mb-0">
                        {hasActiveFilters
                          ? 'Try adjusting your filters or clear them to see all expenses.'
                          : 'Start by adding your first expense above.'}
                      </p>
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
            <div className="card-footer bg-white py-2">
              <div className="d-flex justify-content-between align-items-center flex-wrap gap-2">
                <div className="d-flex align-items-center gap-2">
                  <label htmlFor="pageSize" className="text-muted small mb-0">
                    Show:
                  </label>
                  <select
                    id="pageSize"
                    className="form-select form-select-sm w-auto"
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
                  <span className="text-muted small">
                    Showing {pagination.pageIndex * pagination.pageSize + 1} to{' '}
                    {Math.min(
                      (pagination.pageIndex + 1) * pagination.pageSize,
                      data.pagination.total,
                    )}{' '}
                    of {data.pagination.total}
                  </span>
                </div>
                {table.getPageCount() > 1 && (
                  <nav className="pagination-scroll" aria-label="Expense table pagination">
                    <ul className="pagination pagination-sm mb-0">
                      <li className={`page-item ${!table.getCanPreviousPage() ? 'disabled' : ''}`}>
                        <button
                          className="page-link"
                          onClick={() => table.previousPage()}
                          disabled={!table.getCanPreviousPage()}
                          aria-label="Previous page"
                        >
                          Previous
                        </button>
                      </li>
                      {[...Array(table.getPageCount())].map((_, i) => (
                        <li
                          key={i}
                          className={`page-item ${pagination.pageIndex === i ? 'active' : ''}`}
                        >
                          <button
                            className="page-link"
                            onClick={() => table.setPageIndex(i)}
                            aria-label={`Page ${i + 1}`}
                            aria-current={pagination.pageIndex === i ? 'page' : undefined}
                          >
                            {i + 1}
                          </button>
                        </li>
                      ))}
                      <li className={`page-item ${!table.getCanNextPage() ? 'disabled' : ''}`}>
                        <button
                          className="page-link"
                          onClick={() => table.nextPage()}
                          disabled={!table.getCanNextPage()}
                          aria-label="Next page"
                        >
                          Next
                        </button>
                      </li>
                    </ul>
                  </nav>
                )}
              </div>
            </div>
          )}
        </div>
      </div>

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
