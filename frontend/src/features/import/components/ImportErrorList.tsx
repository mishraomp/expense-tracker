import { Heading } from '@astryxdesign/core/Heading';
import { VStack } from '@astryxdesign/core/Stack';
import {
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import type { ErrorDetail } from '../types/import.types';

interface ImportErrorListProps {
  errors: ErrorDetail[];
}

export function ImportErrorList({ errors }: ImportErrorListProps) {
  if (!errors || errors.length === 0) {
    return null;
  }

  return (
    <VStack gap={2}>
      <Heading level={4}>Validation Errors ({errors.length})</Heading>
      <div className="scroll-x error-list-scroll">
        <div className="stack-table">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHeaderCell scope="col">Row</TableHeaderCell>
                <TableHeaderCell scope="col">Errors</TableHeaderCell>
              </TableRow>
            </TableHeader>
            <TableBody>
              {errors.map((row, index) => (
                <TableRow key={index}>
                  <TableCell data-label="Row" className="strong">
                    {row.row}
                  </TableCell>
                  <TableCell data-label="Errors">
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
    </VStack>
  );
}
