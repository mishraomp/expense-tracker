import { AppDialog } from '@/components/ui/AppDialog';
import ExpenseForm from './ExpenseForm';
import type { Expense } from '../types/expense.types';

interface ExpenseFormModalProps {
  isOpen: boolean;
  expense: Expense | null;
  onClose: () => void;
  onSaved: () => void;
}

export default function ExpenseFormModal({
  isOpen,
  expense,
  onClose,
  onSaved,
}: ExpenseFormModalProps) {
  if (!isOpen) return null;

  return (
    <AppDialog
      isOpen
      onClose={onClose}
      title={expense ? 'Edit Expense' : 'Add New Expense'}
      width="56rem"
    >
      <ExpenseForm expense={expense || undefined} onSuccess={onSaved} onCancel={onClose} />
    </AppDialog>
  );
}
