import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import {
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { AppDialog } from '@/components/ui/AppDialog';
import { useSubcategoryLineItems } from '../hooks/useReports';
import type { SubcategoryBreakdownItem } from '../types/reports.types';
import Decimal from 'decimal.js';

interface Props {
  isOpen: boolean;
  subcategory: SubcategoryBreakdownItem | null;
  startDate: string;
  endDate: string;
  excludeTagIds?: string;
  onClose: () => void;
}

export const SubcategoryLineItemsModal = ({
  isOpen,
  subcategory,
  startDate,
  endDate,
  excludeTagIds,
  onClose,
}: Props) => {
  const query = useSubcategoryLineItems({
    subcategoryId: subcategory?.subcategoryId || '',
    startDate,
    endDate,
    excludeTagIds,
  });

  if (!isOpen || !subcategory) return null;

  return (
    <AppDialog
      isOpen
      onClose={onClose}
      title={`${subcategory.subcategoryName} (${subcategory.categoryName})`}
      width="48rem"
    >
      <VStack gap={3}>
        {query.isLoading && <Spinner label="Loading..." />}
        {query.isError && (
          <Banner
            status="error"
            title={`Error loading line items: ${query.error?.message || 'Unknown error'}`}
          />
        )}
        {query.isSuccess && query.data.items.length === 0 && (
          <Banner
            status="info"
            title="No line items found for this subcategory. Line items are only shown when expenses have been itemized with specific subcategories."
          />
        )}
        {query.isSuccess && query.data.items.length > 0 && (
          <>
            <div className="total-line">
              <strong>Total:</strong>{' '}
              <span className="strong">${new Decimal(query.data.total).toFixed(2)}</span>
              <span className="text-subtle">
                ({query.data.items.length} line item
                {query.data.items.length !== 1 ? 's' : ''})
              </span>
            </div>
            <div className="scroll-x">
              <div className="stack-table">
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHeaderCell>Date</TableHeaderCell>
                      <TableHeaderCell>Item Name</TableHeaderCell>
                      <TableHeaderCell className="num">Amount</TableHeaderCell>
                      <TableHeaderCell>From Expense</TableHeaderCell>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {query.data.items.map((item) => (
                      <TableRow key={item.id}>
                        <TableCell data-label="Date" className="nowrap">
                          {item.expenseDate}
                        </TableCell>
                        <TableCell data-label="Item Name" className="strong">
                          {item.name}
                        </TableCell>
                        <TableCell data-label="Amount" className="num">
                          ${new Decimal(item.amount).toFixed(2)}
                        </TableCell>
                        <TableCell data-label="From Expense" className="text-subtle">
                          {item.expenseDescription || '(No description)'}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </div>
            </div>
          </>
        )}
        <HStack justify="between" vAlign="center" gap={2} wrap="wrap">
          <Text type="supporting">
            Date range: {startDate} to {endDate}
          </Text>
          <Button label="Close" variant="secondary" size="sm" onClick={onClose} />
        </HStack>
      </VStack>
    </AppDialog>
  );
};
