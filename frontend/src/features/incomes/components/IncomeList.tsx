import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Badge } from '@astryxdesign/core/Badge';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { pixel, proportional, Table, type TableColumn } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { useState } from 'react';
import type { Income } from '../types/income.types';
import { toYYYYMMDD } from '@/services/date';

type Row = Income & Record<string, unknown>;

interface IncomeListProps {
  incomes: Income[];
  onEdit: (income: Income) => void;
  onDelete: (id: string) => void;
}

export function IncomeList({ incomes, onEdit, onDelete }: IncomeListProps) {
  const [deleteId, setDeleteId] = useState<string | null>(null);

  const formatCurrency = (amount: number) => {
    return new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(amount);
  };

  const formatDate = (dateString: string) => toYYYYMMDD(dateString);

  const formatSource = (source: string) => {
    return source.charAt(0).toUpperCase() + source.slice(1);
  };

  const formatFrequency = (freq: string) => {
    return freq.replace('_', ' ').replace(/\b\w/g, (l) => l.toUpperCase());
  };

  if (incomes.length === 0) {
    return (
      <Card>
        <EmptyState title="No income records found" isCompact />
      </Card>
    );
  }

  const recurringBadge = (income: Income) => (
    <Badge
      label={income.isRecurring ? 'Recurring' : 'One-time'}
      variant={income.isRecurring ? 'info' : 'neutral'}
    />
  );

  const columns: TableColumn<Row>[] = [
    {
      key: 'date',
      header: 'Date',
      width: pixel(130),
      renderCell: (i) => <span className="nowrap">{formatDate(i.date)}</span>,
    },
    {
      key: 'amount',
      header: 'Amount',
      align: 'end',
      width: pixel(120),
      renderCell: (i) => (
        <Text weight="semibold" hasTabularNumbers>
          {formatCurrency(i.amount)}
        </Text>
      ),
    },
    {
      key: 'source',
      header: 'Source',
      width: pixel(100),
      renderCell: (i) => formatSource(i.source),
    },
    {
      key: 'frequency',
      header: 'Frequency',
      width: pixel(115),
      renderCell: (i) => formatFrequency(i.frequency),
    },
    {
      key: 'employer',
      header: 'Employer',
      width: pixel(115),
      renderCell: (i) => i.employer || '-',
    },
    {
      key: 'description',
      header: 'Description',
      width: proportional(2, { minWidth: 110 }),
      renderCell: (i) => i.description || '-',
    },
    { key: 'isRecurring', header: 'Recurring', width: pixel(115), renderCell: recurringBadge },
    {
      key: 'actions',
      header: 'Actions',
      align: 'end',
      // Column widths are a library setting and take pixels.
      width: pixel(100),
      renderCell: (i) => (
        <HStack gap={1} justify="end">
          <Button
            label="Edit"
            tooltip="Edit"
            size="sm"
            variant="ghost"
            isIconOnly
            icon={<i className="bi bi-pencil" aria-hidden="true" />}
            onClick={() => onEdit(i)}
          />
          <Button
            label="Delete"
            tooltip="Delete"
            size="sm"
            variant="ghost"
            isIconOnly
            icon={<i className="bi bi-trash" aria-hidden="true" />}
            onClick={() => setDeleteId(i.id)}
          />
        </HStack>
      ),
    },
  ];

  return (
    <>
      <div className="only-narrow">
        <VStack gap={3}>
          {incomes.map((income) => (
            <Card key={income.id}>
              <VStack gap={2}>
                <HStack justify="between" gap={2}>
                  <Text>{formatDate(income.date)}</Text>
                  <Text weight="semibold" hasTabularNumbers>
                    {formatCurrency(income.amount)}
                  </Text>
                </HStack>
                <HStack gap={2} wrap="wrap" vAlign="center">
                  <Badge label={formatSource(income.source)} />
                  <Text type="supporting">{formatFrequency(income.frequency)}</Text>
                  {recurringBadge(income)}
                </HStack>
                {income.employer && <Text>{income.employer}</Text>}
                {income.description && (
                  <Text type="supporting" wordBreak="break-word">
                    {income.description}
                  </Text>
                )}
                <HStack gap={2}>
                  <Button
                    label={`Edit income from ${formatDate(income.date)}`}
                    size="sm"
                    isIconOnly
                    icon={<i className="bi bi-pencil" aria-hidden="true" />}
                    onClick={() => onEdit(income)}
                  />
                  <Button
                    label={`Delete income from ${formatDate(income.date)}`}
                    size="sm"
                    isIconOnly
                    icon={<i className="bi bi-trash" aria-hidden="true" />}
                    onClick={() => setDeleteId(income.id)}
                  />
                </HStack>
              </VStack>
            </Card>
          ))}
        </VStack>
      </div>

      <div className="only-wide">
        <Card>
          <Table
            data={incomes as Row[]}
            columns={columns}
            idKey="id"
            hasHover
            textOverflow="wrap"
            density="compact"
          />
        </Card>
      </div>

      <AlertDialog
        isOpen={deleteId !== null}
        onOpenChange={(open) => !open && setDeleteId(null)}
        title="Confirm Delete"
        description="Are you sure you want to delete this income record?"
        actionLabel="Delete"
        actionVariant="destructive"
        onAction={() => {
          if (deleteId) onDelete(deleteId);
          setDeleteId(null);
        }}
      />
    </>
  );
}
