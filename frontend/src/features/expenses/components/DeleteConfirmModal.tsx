import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { toYYYYMMDD } from '@/services/date';

interface DeleteConfirmModalProps {
  isOpen: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  expenseAmount: number;
  expenseDate: string;
}

export default function DeleteConfirmModal({
  isOpen,
  onConfirm,
  onCancel,
  expenseAmount,
  expenseDate,
}: DeleteConfirmModalProps) {
  if (!isOpen) return null;

  const formatAmount = (amount: number) => {
    return new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(amount);
  };

  const formatDate = (dateString: string) => toYYYYMMDD(dateString);

  return (
    <AlertDialog
      isOpen
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title="Confirm Delete"
      description={`Delete the expense of ${formatAmount(expenseAmount)} on ${formatDate(expenseDate)}? This action cannot be undone.`}
      actionLabel="Delete Expense"
      onAction={onConfirm}
    />
  );
}
