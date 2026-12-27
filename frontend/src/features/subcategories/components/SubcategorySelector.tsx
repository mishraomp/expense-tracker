import { SelectField } from '@/components/ui/Field';
import { useEffect } from 'react';
import { useSubcategories } from '../../expenses/api/subcategoryApi';

interface Props {
  categoryId?: string;
  value?: string | null;
  onChange: (value: string | '') => void;
  disabled?: boolean;
  /** Size variant: 'sm' | 'default' */
  size?: 'sm' | 'default';
  /** Label text (default: 'Subcategory'). Set to empty string to hide label */
  label?: string;
  /** Placeholder for empty option (default: 'None') */
  placeholder?: string;
  /** Hide the label entirely (default: false) */
  hideLabel?: boolean;
}

export default function SubcategorySelector({
  categoryId,
  value,
  onChange,
  disabled,
  size = 'default',
  label = 'Subcategory',
  placeholder = 'None',
  hideLabel = false,
}: Props) {
  const { data: subcategories, isLoading } = useSubcategories(categoryId);

  useEffect(() => {
    // If category changes, and current value is not in list, clear it
    // Wait for the list: clearing while it loads would drop the saved value.
    if (!categoryId || !subcategories) return;
    if (subcategories.length === 0) {
      if (value) onChange('');
      return;
    }
    const exists = subcategories.some((s) => s.id === value);
    if (!exists && value) onChange('');
  }, [categoryId, subcategories, value, onChange]);

  if (!categoryId) return null;

  return (
    <SelectField
      label={label || 'Subcategory'}
      isLabelHidden={hideLabel || !label}
      className={size === 'sm' ? 'field--sm' : undefined}
      value={value || ''}
      onChange={(e) => onChange(e.target.value)}
      disabled={disabled || isLoading}
    >
      <option value="">{placeholder}</option>
      {(subcategories || []).map((s) => (
        <option key={s.id} value={s.id}>
          {s.name}
        </option>
      ))}
    </SelectField>
  );
}
