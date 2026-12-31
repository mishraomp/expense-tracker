import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import ExpenseItemForm from '@/features/expenses/components/ExpenseItemForm';

vi.mock('@/features/expenses/api/taxRateApi', () => ({
  useTaxRates: () => ({ gstRate: 5, pstRate: 7 }),
}));
vi.mock('@/features/subcategories/components/SubcategorySelector', () => ({
  default: () => null,
}));

describe('ExpenseItemForm tax boxes', () => {
  it('starts with the tax of the expense, so its first item does not clear it', () => {
    render(<ExpenseItemForm categories={[]} onAddItem={vi.fn()} defaultGstApplicable />);
    expect(screen.getByRole('checkbox', { name: 'GST' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'PST' })).not.toBeChecked();
  });
});
