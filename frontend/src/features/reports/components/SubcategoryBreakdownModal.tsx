import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { AppDialog } from '@/components/ui/AppDialog';
import { SubcategoryBreakdownChart } from './SubcategoryBreakdownChart';
import type { SubcategoryBreakdownItem } from '../types/reports.types';

interface Props {
  isOpen: boolean;
  data: SubcategoryBreakdownItem[];
  month: string | null;
  onClose: () => void;
}

export default function SubcategoryBreakdownModal({ isOpen, data, month, onClose }: Props) {
  if (!isOpen) return null;

  return (
    <AppDialog isOpen onClose={onClose} title={`Subcategory Breakdown — ${month}`} width="64rem">
      <VStack gap={3}>
        <SubcategoryBreakdownChart data={data} />
        <HStack justify="end">
          <Button label="Close" variant="secondary" size="sm" onClick={onClose} />
        </HStack>
      </VStack>
    </AppDialog>
  );
}
