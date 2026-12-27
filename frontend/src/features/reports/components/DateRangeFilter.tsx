import { Button } from '@astryxdesign/core/Button';
import { HStack } from '@astryxdesign/core/Stack';
import { InputField } from '@/components/ui/Field';
import { toYYYYMMDD } from '@/services/date';

export interface DateRangeValue {
  startDate: string;
  endDate: string;
}

export interface DateRangeFilterProps {
  startDate: string;
  endDate: string;
  onStartDateChange: (date: string) => void;
  onEndDateChange: (date: string) => void;
  onQuickPresetClick?: (preset: 'today' | 'week' | 'month' | 'quarter' | 'year' | 'all') => void;
  disabled?: boolean;
}

const PRESETS = [
  ['today', 'Today', 'Today'],
  ['week', 'Week', 'This week'],
  ['month', 'Month', 'This month'],
  ['quarter', 'Quarter', 'This quarter'],
  ['year', 'Year', 'This year'],
  ['all', 'All', 'All time'],
] as const;

export function DateRangeFilter({
  startDate,
  endDate,
  onStartDateChange,
  onEndDateChange,
  onQuickPresetClick,
  disabled = false,
}: DateRangeFilterProps) {
  const handleQuickPreset = (preset: 'today' | 'week' | 'month' | 'quarter' | 'year' | 'all') => {
    const now = new Date();

    switch (preset) {
      case 'today': {
        const today = toYYYYMMDD(now);
        onStartDateChange(today);
        onEndDateChange(today);
        break;
      }
      case 'week': {
        const dayOfWeek = now.getDay();
        const start = new Date(now);
        start.setDate(now.getDate() - dayOfWeek);
        const end = new Date(start);
        end.setDate(start.getDate() + 6);
        onStartDateChange(toYYYYMMDD(start));
        onEndDateChange(toYYYYMMDD(end));
        break;
      }
      case 'month': {
        const start = new Date(now.getFullYear(), now.getMonth(), 1);
        const end = new Date(now.getFullYear(), now.getMonth() + 1, 0);
        onStartDateChange(toYYYYMMDD(start));
        onEndDateChange(toYYYYMMDD(end));
        break;
      }
      case 'quarter': {
        const quarter = Math.floor(now.getMonth() / 3);
        const start = new Date(now.getFullYear(), quarter * 3, 1);
        const end = new Date(now.getFullYear(), quarter * 3 + 3, 0);
        onStartDateChange(toYYYYMMDD(start));
        onEndDateChange(toYYYYMMDD(end));
        break;
      }
      case 'year': {
        const start = new Date(now.getFullYear(), 0, 1);
        const end = new Date(now.getFullYear(), 11, 31);
        onStartDateChange(toYYYYMMDD(start));
        onEndDateChange(toYYYYMMDD(end));
        break;
      }
      case 'all':
        onStartDateChange('');
        onEndDateChange('');
        break;
    }

    onQuickPresetClick?.(preset);
  };

  return (
    <HStack gap={3} wrap="wrap" vAlign="end">
      <InputField
        label="Start Date"
        type="date"
        value={startDate}
        onChange={(e) => onStartDateChange(e.target.value)}
        disabled={disabled}
      />
      <InputField
        label="End Date"
        type="date"
        value={endDate}
        onChange={(e) => onEndDateChange(e.target.value)}
        disabled={disabled}
      />
      <div className="chip-row" role="group" aria-label="Quick date presets">
        {PRESETS.map(([preset, label, title]) => (
          <Button
            key={preset}
            label={label}
            tooltip={title}
            size="sm"
            variant="secondary"
            isDisabled={disabled}
            onClick={() => handleQuickPreset(preset)}
          />
        ))}
      </div>
    </HStack>
  );
}
