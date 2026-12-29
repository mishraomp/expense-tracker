import api from '@/services/api';
import type {
  SpendingOverTimeQuery,
  SpendingOverTimeResponse,
  SpendingByCategoryQuery,
  CategoryBreakdownItem,
  SpendingByCategoryTagsQuery,
  SpendingByCategoryTagsResponse,
  SpendingBySubcategoryQuery,
  SubcategoryBreakdownItem,
  BudgetVsActualQuery,
  BudgetVsActualPoint,
  CategoryBudgetReportRow,
  SubcategoryBudgetReportRow,
  BudgetReportQuery,
  IncomeVsExpenseQuery,
  IncomeVsExpenseResponse,
  TopExpenseItem,
  TopExpenseItemsQuery,
  ItemSearchQuery,
  ItemSearchResponse,
  SubcategoryLineItemsQuery,
  SubcategoryLineItemsResponse,
} from '../types/reports.types';

export const reportsApi = {
  getSpendingOverTime: async (query: SpendingOverTimeQuery): Promise<SpendingOverTimeResponse> => {
    const { data } = await api.get<SpendingOverTimeResponse>('/reports/spending-over-time', {
      params: query,
    });
    return data;
  },

  getSpendingByCategory: async (
    query: SpendingByCategoryQuery,
  ): Promise<CategoryBreakdownItem[]> => {
    const { data } = await api.get<CategoryBreakdownItem[]>('/reports/spending-by-category', {
      params: query,
    });
    return data;
  },

  getSpendingByCategoryTags: async (
    query: SpendingByCategoryTagsQuery,
  ): Promise<SpendingByCategoryTagsResponse> => {
    const params = new URLSearchParams();
    params.append('startDate', query.startDate);
    params.append('endDate', query.endDate);
    if (query.categoryId) params.append('categoryId', query.categoryId);
    if (query.tagIds && query.tagIds.length > 0) params.append('tagIds', query.tagIds.join(','));
    if (query.excludeTagIds) params.append('excludeTagIds', query.excludeTagIds);

    const { data } = await api.get<SpendingByCategoryTagsResponse>(
      `/reports/spending-by-category-tags?${params.toString()}`,
    );
    return data;
  },

  getSpendingBySubcategory: async (
    query: SpendingBySubcategoryQuery,
  ): Promise<SubcategoryBreakdownItem[]> => {
    const { data } = await api.get<SubcategoryBreakdownItem[]>('/reports/spending-by-subcategory', {
      params: query,
    });
    return data;
  },

  getBudgetVsActual: async (query: BudgetVsActualQuery): Promise<BudgetVsActualPoint[]> => {
    const { data } = await api.get<BudgetVsActualPoint[]>('/reports/budget-vs-actual', {
      params: query,
    });
    return data;
  },

  // New: Budget reports based on DB views
  getCategoryBudgetReport: async (query: BudgetReportQuery): Promise<CategoryBudgetReportRow[]> => {
    const { data } = await api.get<any[]>('/reports/budgets/categories', { params: query });
    // Map snake_case -> camelCase and normalize dates
    return data.map((r) => ({
      categoryId: r.category_id,
      categoryName: r.category_name,
      categoryType: r.category_type,
      colorCode: r.color_code ?? null,
      icon: r.icon ?? null,
      budgetAmount: r.budget_amount ?? null,
      budgetPeriod: r.budget_period ?? null,
      periodStart: r.period_start ? String(r.period_start).slice(0, 10) : null,
      periodEnd: r.period_end ? String(r.period_end).slice(0, 10) : null,
      totalSpent: r.total_spent,
      percentUsed: r.percent_used ?? null,
      remainingBudget: r.remaining_budget ?? null,
      isOverBudget: !!r.is_over_budget,
      overBudgetAmount: r.over_budget_amount ?? null,
    }));
  },

  getSubcategoryBudgetReport: async (
    query: BudgetReportQuery,
  ): Promise<SubcategoryBudgetReportRow[]> => {
    const { data } = await api.get<any[]>('/reports/budgets/subcategories', { params: query });
    return data.map((r) => ({
      subcategoryId: r.subcategory_id,
      subcategoryName: r.subcategory_name,
      categoryId: r.category_id,
      categoryName: r.category_name,
      categoryType: r.category_type,
      categoryColor: r.category_color ?? null,
      categoryIcon: r.category_icon ?? null,
      budgetAmount: r.budget_amount ?? null,
      budgetPeriod: r.budget_period ?? null,
      periodStart: r.period_start ? String(r.period_start).slice(0, 10) : null,
      periodEnd: r.period_end ? String(r.period_end).slice(0, 10) : null,
      totalSpent: r.total_spent,
      percentUsed: r.percent_used ?? null,
      remainingBudget: r.remaining_budget ?? null,
      isOverBudget: !!r.is_over_budget,
      overBudgetAmount: r.over_budget_amount ?? null,
    }));
  },

  getIncomeVsExpense: async (query: IncomeVsExpenseQuery): Promise<IncomeVsExpenseResponse> => {
    const { data } = await api.get<IncomeVsExpenseResponse>('/reports/income-vs-expense', {
      params: query,
    });
    return data;
  },

  /**
   * Get total budget amount for a date range.
   * Sums all budgets (category and subcategory level) that overlap with the date range.
   */
  getTotalBudget: async (query: {
    startDate: string;
    endDate: string;
  }): Promise<{ totalBudget: number }> => {
    const { data } = await api.get<{ totalBudget: number }>('/reports/budgets/total', {
      params: query,
    });
    return data;
  },

  /**
   * Get total expenses against budgeted categories for a date range.
   * Only includes expenses where the category/subcategory has a budget that overlaps the range.
   */
  getBudgetedExpenses: async (query: {
    startDate: string;
    endDate: string;
    excludeTagIds?: string;
  }): Promise<{ budgetedExpenses: number }> => {
    const { data } = await api.get<{ budgetedExpenses: number }>('/reports/budgets/expenses', {
      params: query,
    });
    return data;
  },

  /**
   * Get top expense items aggregated by name.
   * Returns items sorted by total amount descending.
   */
  getTopExpenseItems: async (query: TopExpenseItemsQuery): Promise<TopExpenseItem[]> => {
    const { data } = await api.get<TopExpenseItem[]>('/reports/items/top', {
      params: query,
    });
    return data;
  },

  /**
   * Search expense items by name.
   * Supports partial matching and pagination.
   */
  searchExpenseItems: async (query: ItemSearchQuery): Promise<ItemSearchResponse> => {
    const { data } = await api.get<ItemSearchResponse>('/reports/items/search', {
      params: query,
    });
    return data;
  },

  /**
   * Get line items for a specific subcategory within date range.
   * Returns both direct expense items and expenses with the subcategory.
   */
  getSubcategoryLineItems: async (
    query: SubcategoryLineItemsQuery,
  ): Promise<SubcategoryLineItemsResponse> => {
    const { subcategoryId, startDate, endDate, excludeTagIds } = query;
    const { data } = await api.get<SubcategoryLineItemsResponse>(
      `/reports/subcategory/${subcategoryId}/items`,
      {
        params: { startDate, endDate, excludeTagIds },
      },
    );
    return data;
  },
};
