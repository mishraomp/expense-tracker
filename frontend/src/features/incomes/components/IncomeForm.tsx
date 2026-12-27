import { Button } from '@astryxdesign/core/Button';
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput';
import { DateInput } from '@astryxdesign/core/DateInput';
import type { ISODateString } from '@astryxdesign/core/Calendar';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { Selector } from '@astryxdesign/core/Selector';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { TextArea } from '@astryxdesign/core/TextArea';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';
import type { CreateIncomeRequest, IncomeSource, IncomeFrequency } from '../types/income.types';
import { toYYYYMMDD } from '@/services/date';
import UploadWidget from '../../attachments/UploadWidget';

const SOURCES = [
  { value: 'salary', label: 'Salary' },
  { value: 'bonus', label: 'Bonus' },
  { value: 'investment', label: 'Investment' },
  { value: 'rental', label: 'Rental' },
  { value: 'freelance', label: 'Freelance' },
  { value: 'gift', label: 'Gift' },
  { value: 'other', label: 'Other' },
];

const FREQUENCIES = [
  { value: 'one_time', label: 'One Time' },
  { value: 'weekly', label: 'Weekly' },
  { value: 'biweekly', label: 'Biweekly' },
  { value: 'monthly', label: 'Monthly' },
  { value: 'quarterly', label: 'Quarterly' },
  { value: 'annual', label: 'Annual' },
];

interface IncomeFormProps {
  onSubmit: (data: CreateIncomeRequest) => Promise<{ id: string }>;
  onCancel: () => void;
  initialData?: Partial<CreateIncomeRequest>;
}

export function IncomeForm({ onSubmit, onCancel, initialData }: IncomeFormProps) {
  const [formData, setFormData] = useState<CreateIncomeRequest>({
    amount: initialData?.amount || 0,
    date: initialData?.date || toYYYYMMDD(new Date()),
    source: initialData?.source || 'salary',
    frequency: initialData?.frequency || 'biweekly',
    description: initialData?.description || '',
    employer: initialData?.employer || '',
    isRecurring: initialData?.isRecurring || false,
    numberOfRecurrences: initialData?.numberOfRecurrences || 12,
  });
  const [showErrors, setShowErrors] = useState(false);
  const [savedIncomeId, setSavedIncomeId] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const missing = !(formData.amount > 0) || !formData.date;
    setShowErrors(missing);
    if (missing) return;
    const result = await onSubmit(formData);
    setSavedIncomeId(result.id);
  };

  return (
    <form onSubmit={handleSubmit} noValidate>
      <VStack gap={4}>
        <Grid columns={{ minWidth: 220, max: 2 }} gap={3}>
          <NumberInput
            label="Amount"
            isRequired
            step={0.01}
            min={0.01}
            value={Number.isFinite(formData.amount) && formData.amount ? formData.amount : null}
            onChange={(amount: number | null) => setFormData({ ...formData, amount: amount ?? 0 })}
            status={
              showErrors && !(formData.amount > 0)
                ? { type: 'error', message: 'Enter an amount above zero' }
                : undefined
            }
          />
          <DateInput
            label="Date"
            isRequired
            value={(formData.date || undefined) as ISODateString | undefined}
            onChange={(date) => setFormData({ ...formData, date: date ?? '' })}
            status={
              showErrors && !formData.date ? { type: 'error', message: 'Enter a date' } : undefined
            }
          />
          <Selector
            label="Source"
            isRequired
            value={formData.source}
            options={SOURCES}
            onChange={(source) => setFormData({ ...formData, source: source as IncomeSource })}
          />
          <Selector
            label="Frequency"
            isRequired
            value={formData.frequency}
            options={FREQUENCIES}
            onChange={(frequency) =>
              setFormData({ ...formData, frequency: frequency as IncomeFrequency })
            }
          />
        </Grid>

        <TextInput
          label="Employer"
          value={formData.employer ?? ''}
          onChange={(employer) => setFormData({ ...formData, employer })}
        />
        <TextArea
          label="Description"
          rows={3}
          value={formData.description ?? ''}
          onChange={(description) => setFormData({ ...formData, description })}
        />
        <CheckboxInput
          label="Recurring Income"
          value={!!formData.isRecurring}
          onChange={(isRecurring) => setFormData({ ...formData, isRecurring })}
        />

        {formData.isRecurring && (
          <NumberInput
            label="Number of Recurrences"
            min={1}
            max={365}
            isIntegerOnly
            value={formData.numberOfRecurrences || null}
            onChange={(count: number | null) =>
              setFormData({ ...formData, numberOfRecurrences: count ?? 0 })
            }
          />
        )}

        <HStack gap={2} justify="end" wrap="wrap">
          <Button label="Cancel" variant="secondary" onClick={onCancel} />
          <Button label="Save Income" type="submit" variant="primary" />
        </HStack>

        {savedIncomeId && (
          <VStack gap={2}>
            <Heading level={3}>Attachments</Heading>
            <UploadWidget
              recordType="income"
              recordId={savedIncomeId}
              onUploadComplete={() => {
                // Optionally refresh income data or show success message
              }}
            />
          </VStack>
        )}
      </VStack>
    </form>
  );
}
