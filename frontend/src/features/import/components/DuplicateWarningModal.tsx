import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import {
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import { AppDialog } from '@/components/ui/AppDialog';
import type { ErrorDetail } from '../types/import.types';

interface DuplicateWarningModalProps {
  duplicates: ErrorDetail[];
  onClose: () => void;
}

export function DuplicateWarningModal({ duplicates, onClose }: DuplicateWarningModalProps) {
  if (duplicates.length === 0) return null;

  return (
    <AppDialog isOpen onClose={onClose} title="Potential Duplicates Detected" width="48rem">
      <VStack gap={3}>
        <p>
          {duplicates.length} row{duplicates.length > 1 ? 's' : ''} may be duplicates. The following
          rows were imported but may already exist. Review and delete as needed.
        </p>
        <Banner
          status="warning"
          title="Verify dates, amounts, and descriptions to avoid double-counting."
        />
        <div className="scroll-x error-list-scroll">
          <div className="stack-table">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHeaderCell scope="col">Row</TableHeaderCell>
                  <TableHeaderCell scope="col">Warning</TableHeaderCell>
                </TableRow>
              </TableHeader>
              <TableBody>
                {duplicates.map((row, index) => (
                  <TableRow key={index}>
                    <TableCell data-label="Row" className="strong">
                      {row.row}
                    </TableCell>
                    <TableCell data-label="Warning">
                      <ul className="plain-list">
                        {row.errors.map((message, i) => (
                          <li key={i}>{message}</li>
                        ))}
                      </ul>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        </div>
        <HStack justify="end">
          <Button label="I Understand" variant="primary" onClick={onClose} />
        </HStack>
      </VStack>
    </AppDialog>
  );
}
