import { AppDialog } from '@/components/ui/AppDialog';
import type { CreateIncomeRequest, Income } from '../types/income.types';
import { IncomeForm } from './IncomeForm';

interface IncomeFormModalProps {
  isOpen: boolean;
  onClose: () => void;
  onSubmit: (data: CreateIncomeRequest) => Promise<{ id: string }>;
  editingIncome?: Income | null;
}

export function IncomeFormModal({
  isOpen,
  onClose,
  onSubmit,
  editingIncome,
}: IncomeFormModalProps) {
  if (!isOpen) return null;

  const handleSubmit = async (data: CreateIncomeRequest) => {
    const result = await onSubmit(data);
    onClose();
    return result;
  };

  return (
    <AppDialog
      isOpen
      onClose={onClose}
      title={editingIncome ? 'Edit Income' : 'Add New Income'}
      width="40rem"
    >
      <IncomeForm
        onSubmit={handleSubmit}
        onCancel={onClose}
        initialData={
          editingIncome
            ? {
                amount: editingIncome.amount,
                date: editingIncome.date,
                source: editingIncome.source,
                frequency: editingIncome.frequency,
                description: editingIncome.description ?? undefined,
                employer: editingIncome.employer ?? undefined,
                isRecurring: editingIncome.isRecurring ?? undefined,
              }
            : undefined
        }
      />
    </AppDialog>
  );
}
