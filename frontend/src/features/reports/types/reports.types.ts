import type { Expense } from '@/features/expenses/types/expense.types';

export interface SpendingOverTimePoint {
  bucket: string; // YYYY-MM-DD
  amount: string; // decimal string
}

export interface SpendingOverTimeResponse {
  data: SpendingOverTimePoint[];
  meta: { interval: 'day' | 'week' | 'month' };
}

export interface CategoryBreakdownItem {
  categoryId: string;
  categoryName: string;
  colorCode: string | null;
  amount: string; // decimal string
}

export interface SubcategoryBreakdownItem {
  subcategoryId: string;
  subcategoryName: string;
  categoryId: string;
  categoryName: string;
  colorCode: string | null;
  amount: string; // decimal string
}

export interface SpendingOverTimeQuery {
  excludeTagIds?: string; // comma-separated
  startDate: string; // YYYY-MM-DD
  endDate: string;
  interval: 'day' | 'week' | 'month';
  categoryId?: string;
  subcategoryId?: string;
}

export interface SpendingByCategoryQuery {
  excludeTagIds?: string; // comma-separated
  startDate: string;
  endDate: string;
  categoryId?: string;
  subcategoryId?: string;
}

export interface SpendingByCategoryTagsQuery {
  excludeTagIds?: string; // comma-separated
  startDate: string;
  endDate: string;
  categoryId?: string;
  tagIds?: string[];
}

export interface SpendingByCategoryTagsResponse {
  data: Expense[];
  summary: {
    totalAmount: number;
    count: number;
  };
}

export interface SpendingBySubcategoryQuery {
  excludeTagIds?: string; // comma-separated
  startDate: string;
  endDate: string;
  categoryId?: string;
  subcategoryId?: string;
}

// New: Budget Report types (views)
export interface CategoryBudgetReportRow {
  categoryId: string;
  categoryName: string;
  categoryType: 'predefined' | 'custom';
  colorCode: string | null;
  icon: string | null;
  budgetAmount: string | null;
  budgetPeriod: 'monthly' | 'annual' | null;
  periodStart: string | null; // ISO date
  periodEnd: string | null; // ISO date
  totalSpent: string; // decimal string
  percentUsed: string | null; // decimal string
  remainingBudget: string | null; // decimal string
  isOverBudget: boolean;
  overBudgetAmount: string | null;
}

export interface SubcategoryBudgetReportRow {
  subcategoryId: string;
  subcategoryName: string;
  categoryId: string;
  categoryName: string;
  categoryType: 'predefined' | 'custom';
  categoryColor: string | null;
  categoryIcon: string | null;
  budgetAmount: string | null;
  budgetPeriod: 'monthly' | 'annual' | null;
  periodStart: string | null;
  periodEnd: string | null;
  totalSpent: string;
  percentUsed: string | null;
  remainingBudget: string | null;
  isOverBudget: boolean;
  overBudgetAmount: string | null;
}

export interface BudgetReportQuery {
  excludeTagIds?: string; // comma-separated
  startDate?: string;
  endDate?: string;
  categoryId?: string;
  subcategoryId?: string;
}

export interface IncomeVsExpenseQuery {
  excludeTagIds?: string; // comma-separated
  startDate?: string;
  endDate?: string;
}

export interface MonthlyComparison {
  month: string;
  income: number;
  expenses: number;
  netSavings: number;
  savingsRate: number;
}

export interface IncomeVsExpenseResponse {
  totalIncome: number;
  totalExpenses: number;
  netSavings: number;
  savingsRate: number;
  incomeByMonth: MonthlyComparison[];
  expensesBySubcategoryByMonth?: SubcategorySpendingByMonth[];
}

export interface SubcategorySpendingByMonth {
  month: string; // YYYY-MM
  subcategoryId: string;
  subcategoryName: string;
  categoryId: string;
  categoryName: string;
  colorCode?: string | null;
  amount: number;
}

export type ReportType =
  | 'spending-over-time'
  | 'spending-by-category'
  | 'spending-by-subcategory'
  | 'budget-vs-actual'
  | 'income-vs-expense';

// Subcategory line items types
export interface SubcategoryLineItem {
  id: string;
  name: string;
  amount: string;
  expenseId: string;
  expenseDate: string;
  expenseDescription: string | null;
  source: 'item';
}

export interface SubcategoryLineItemsQuery {
  excludeTagIds?: string; // comma-separated
  subcategoryId: string;
  startDate: string;
  endDate: string;
}

export interface SubcategoryLineItemsResponse {
  items: SubcategoryLineItem[];
  total: string;
}
