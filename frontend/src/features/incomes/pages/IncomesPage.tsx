import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { Selector } from '@astryxdesign/core/Selector';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { PageHeader } from '@/components/ui/PageHeader';
import { useState } from 'react';
import { useIncomes, useCreateIncome, useUpdateIncome, useDeleteIncome } from '../hooks/useIncomes';
import { IncomeList } from '../components/IncomeList';
import { IncomeFormModal } from '../components/IncomeFormModal';
import type { Income, CreateIncomeRequest } from '../types/income.types';

export function IncomesPage() {
  const [isModalOpen, setIsModalOpen] = useState(false);
  const [editingIncome, setEditingIncome] = useState<Income | null>(null);

  const now = new Date();
  const [selectedYear, setSelectedYear] = useState<number | 'all'>(now.getFullYear());
  const [selectedMonth, setSelectedMonth] = useState<number | 'all'>('all');

  const query =
    selectedYear === 'all'
      ? undefined
      : {
          year: selectedYear,
          ...(selectedMonth === 'all' ? {} : { month: selectedMonth }),
        };

  const { data: incomes, isLoading, error } = useIncomes(query);
  const createMutation = useCreateIncome();
  const updateMutation = useUpdateIncome();
  const deleteMutation = useDeleteIncome();

  const handleCreate = async (data: CreateIncomeRequest) => {
    const result = await createMutation.mutateAsync(data);
    setIsModalOpen(false);
    return result;
  };

  const handleEdit = (income: Income) => {
    setEditingIncome(income);
    setIsModalOpen(true);
  };

  const handleUpdate = async (data: CreateIncomeRequest) => {
    if (editingIncome) {
      await updateMutation.mutateAsync({ id: editingIncome.id, data });
      setEditingIncome(null);
      setIsModalOpen(false);
      return { id: editingIncome.id };
    }
    return { id: '' };
  };

  const handleDelete = (id: string) => {
    deleteMutation.mutate(id);
  };

  const handleModalClose = () => {
    setIsModalOpen(false);
    setEditingIncome(null);
  };

  const totalIncome = incomes?.reduce((sum, income) => sum + income.amount, 0) || 0;

  const monthLabels = [
    'January',
    'February',
    'March',
    'April',
    'May',
    'June',
    'July',
    'August',
    'September',
    'October',
    'November',
    'December',
  ];

  const yearOptions = (() => {
    const current = now.getFullYear();
    const years: number[] = [];
    for (let y = current + 1; y >= current - 10; y--) {
      years.push(y);
    }
    return years;
  })();

  const periodLabel =
    selectedYear === 'all'
      ? 'All recorded income'
      : selectedMonth === 'all'
        ? `Income for ${selectedYear}`
        : `Income for ${monthLabels[selectedMonth - 1]} ${selectedYear}`;

  return (
    <VStack gap={5}>
      <PageHeader
        title="Income Tracking"
        description="Manage your family income sources"
        actions={
          <Button label="Add Income" variant="primary" onClick={() => setIsModalOpen(true)} />
        }
      />

      <Card>
        <HStack justify="between" vAlign="end" wrap="wrap" gap={4}>
          <HStack gap={3} wrap="wrap">
            <Selector
              label="Year"
              width="12rem"
              value={String(selectedYear)}
              options={[
                { value: 'all', label: 'All years' },
                ...yearOptions.map((y) => ({ value: String(y), label: String(y) })),
              ]}
              onChange={(value) => {
                if (value === 'all') {
                  setSelectedYear('all');
                  setSelectedMonth('all');
                  return;
                }
                setSelectedYear(Number(value));
              }}
            />
            <Selector
              label="Month (optional)"
              width="12rem"
              isDisabled={selectedYear === 'all'}
              value={String(selectedMonth)}
              options={[
                { value: 'all', label: 'All months' },
                ...monthLabels.map((label, idx) => ({ value: String(idx + 1), label })),
              ]}
              onChange={(value) => setSelectedMonth(value === 'all' ? 'all' : Number(value))}
            />
          </HStack>

          {totalIncome > 0 && (
            <VStack hAlign="end">
              <Text type="supporting">{periodLabel}</Text>
              <Heading level={2}>
                $
                {totalIncome.toLocaleString('en-US', {
                  minimumFractionDigits: 2,
                  maximumFractionDigits: 2,
                })}
              </Heading>
            </VStack>
          )}
        </HStack>
      </Card>

      {isLoading && <Spinner label="Loading..." />}

      {error && <Banner status="error" title="Error loading incomes. Please try again." />}

      {!isLoading && !error && incomes && (
        <IncomeList incomes={incomes} onEdit={handleEdit} onDelete={handleDelete} />
      )}

      <IncomeFormModal
        isOpen={isModalOpen}
        onClose={handleModalClose}
        onSubmit={editingIncome ? handleUpdate : handleCreate}
        editingIncome={editingIncome}
      />
    </VStack>
  );
}
