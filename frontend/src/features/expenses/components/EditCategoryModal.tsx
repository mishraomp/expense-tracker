import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { TextInput } from '@astryxdesign/core/TextInput';
import { AppDialog } from '@/components/ui/AppDialog';
import { useEffect, useMemo, useState } from 'react';
import { useCategories, useUpdateCategory } from '../api/categoryApi';
import type { Category } from '../types/expense.types';

interface Props {
  isOpen: boolean;
  categoryId: string | null;
  onClose: () => void;
}

export default function EditCategoryModal({ isOpen, categoryId, onClose }: Props) {
  const { data: categories } = useCategories();
  const update = useUpdateCategory();

  const cat: Category | undefined = useMemo(
    () => (categories || []).find((c) => c.id === categoryId),
    [categories, categoryId],
  );

  const [name, setName] = useState('');
  const [colorCode, setColorCode] = useState('');
  const [icon, setIcon] = useState('');

  useEffect(() => {
    if (isOpen && cat) {
      // Defer state updates to avoid synchronous setState in effects
      setTimeout(() => {
        setName(cat.name || '');
        setColorCode(cat.colorCode || '');
        setIcon(cat.icon || '');
      }, 0);
    }
    if (!isOpen) {
      setTimeout(() => {
        setName('');
        setColorCode('');
        setIcon('');
      }, 0);
    }
  }, [isOpen, cat]);

  if (!isOpen || !cat) return null;

  const isPredefined = cat.type === 'predefined';

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    if (!categoryId) return;

    const payload: { name?: string; colorCode?: string; icon?: string } = isPredefined
      ? {
          // Only the color of a predefined category can be changed here
          colorCode: colorCode || undefined,
        }
      : {
          name: name || undefined,
          colorCode: colorCode || undefined,
          icon: icon || undefined,
        };

    await update.mutateAsync({ id: categoryId, data: payload });
    onClose();
  };

  return (
    <AppDialog isOpen onClose={onClose} title="Edit Category" width="28rem">
      <form onSubmit={handleSubmit}>
        <VStack gap={4}>
          <TextInput
            label="Name"
            isRequired
            value={name}
            onChange={(value) => setName(value.slice(0, 100))}
            isDisabled={isPredefined}
          />
          <TextInput
            label="Color (hex)"
            placeholder="#RRGGBB"
            value={colorCode}
            onChange={setColorCode}
          />
          <TextInput label="Icon" value={icon} onChange={setIcon} isDisabled={isPredefined} />
          <HStack justify="end" gap={2}>
            <Button label="Cancel" variant="secondary" onClick={onClose} />
            <Button label="Save" type="submit" variant="primary" isDisabled={update.isPending} />
          </HStack>
        </VStack>
      </form>
    </AppDialog>
  );
}
