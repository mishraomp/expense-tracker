import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { TextInput } from '@astryxdesign/core/TextInput';
import { AppDialog } from '@/components/ui/AppDialog';
import { useEffect, useState } from 'react';
import { useCreateCategory } from '../api/categoryApi';

interface Props {
  isOpen: boolean;
  onClose: () => void;
}

export default function CreateCategoryModal({ isOpen, onClose }: Props) {
  const [name, setName] = useState('');
  const [colorCode, setColorCode] = useState('');
  const [icon, setIcon] = useState('');
  const createCategory = useCreateCategory();

  useEffect(() => {
    if (!isOpen) {
      // Defer state resets to avoid calling setState synchronously in an effect
      setTimeout(() => {
        setName('');
        setColorCode('');
        setIcon('');
      }, 0);
    }
  }, [isOpen]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    const payload = {
      name,
      colorCode: colorCode || undefined,
      icon: icon || undefined,
    };

    await createCategory.mutateAsync(payload);
    onClose();
  };

  if (!isOpen) return null;

  return (
    <AppDialog isOpen onClose={onClose} title="Create Category" width="28rem">
      <form onSubmit={handleSubmit}>
        <VStack gap={4}>
          <TextInput
            label="Name"
            isRequired
            value={name}
            onChange={(value) => setName(value.slice(0, 100))}
          />
          <TextInput
            label="Color (hex)"
            placeholder="#RRGGBB"
            value={colorCode}
            onChange={setColorCode}
          />
          <TextInput label="Icon" value={icon} onChange={setIcon} />
          <HStack justify="end" gap={2}>
            <Button label="Cancel" variant="secondary" onClick={onClose} />
            <Button
              label="Create"
              type="submit"
              variant="primary"
              isDisabled={createCategory.isPending}
            />
          </HStack>
        </VStack>
      </form>
    </AppDialog>
  );
}
