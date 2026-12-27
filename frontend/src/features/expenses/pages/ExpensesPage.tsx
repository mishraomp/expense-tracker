import { Button } from '@astryxdesign/core/Button';
import { VStack } from '@astryxdesign/core/Stack';
import { PageHeader } from '@/components/ui/PageHeader';
import ExpenseFormModal from '../components/ExpenseFormModal';
import ExpensesTable from '../components/ExpensesTable';
import { useState, useMemo } from 'react';
import type { ExpenseListQuery } from '../types/expense.types';
import type { Expense } from '../types/expense.types';

// Helper to get current month start date (YYYY-MM-01)
function getCurrentMonthStart(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-01`;
}

// Helper to get today's date (YYYY-MM-DD)
function getToday(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
}

export default function ExpensesPage() {
  // Initialize filters with current month date range
  const defaultFilters = useMemo(
    () => ({
      startDate: getCurrentMonthStart(),
      endDate: getToday(),
    }),
    [],
  );

  const [filters, setFilters] =
    useState<Omit<ExpenseListQuery, 'page' | 'pageSize' | 'sortOrder'>>(defaultFilters);
  const [editingExpense, setEditingExpense] = useState<Expense | null>(null);
  const [isFormOpen, setIsFormOpen] = useState(false);

  const handleExpenseSaved = () => {
    setEditingExpense(null);
    setIsFormOpen(false);
  };

  const handleEdit = (expense: Expense) => {
    setEditingExpense(expense);
    setIsFormOpen(true);
  };

  const handleCloseForm = () => {
    setEditingExpense(null);
    setIsFormOpen(false);
  };

  return (
    <VStack gap={4}>
      <PageHeader
        title="Expenses"
        description="Manage your expenses and track your spending"
        actions={
          <Button
            label="Add Expense"
            variant="primary"
            onClick={() => {
              setEditingExpense(null);
              setIsFormOpen(true);
            }}
          />
        }
      />

      <ExpensesTable onEdit={handleEdit} filters={filters} onFilterChange={setFilters} />

      <ExpenseFormModal
        isOpen={isFormOpen}
        expense={editingExpense}
        onClose={handleCloseForm}
        onSaved={handleExpenseSaved}
      />
    </VStack>
  );
}
