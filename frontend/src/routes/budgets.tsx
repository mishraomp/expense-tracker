import { createFileRoute } from '@tanstack/react-router';
import BudgetsPage from '@/features/budgets/pages/BudgetsPage';

export const Route = createFileRoute('/budgets')({
  component: BudgetsPage,
});
