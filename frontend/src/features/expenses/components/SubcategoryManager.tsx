import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';
import {
  useSubcategories,
  useCreateSubcategory,
  useDeleteSubcategory,
  useUpdateSubcategory,
} from '../api/subcategoryApi';
import type { Category } from '../types/expense.types';

interface SubcategoryManagerProps {
  category: Category;
}

export default function SubcategoryManager({ category }: SubcategoryManagerProps) {
  const { data: subcategories, isLoading } = useSubcategories(category.id);
  const create = useCreateSubcategory();
  const del = useDeleteSubcategory();
  const upd = useUpdateSubcategory();
  const [name, setName] = useState('');
  const [isAdding, setIsAdding] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState('');

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      await create.mutateAsync({ name: name.trim(), categoryId: category.id });
      setName('');
      setIsAdding(false);
    } catch (err) {
      console.error('Failed to create subcategory:', err);
    }
  };

  const handleStartEdit = (id: string, currentName: string) => {
    setEditingId(id);
    setEditingName(currentName);
  };

  const handleSaveEdit = async () => {
    if (!editingId) return;
    const trimmed = editingName.trim();
    if (!trimmed) return;
    try {
      await upd.mutateAsync({ id: editingId, data: { name: trimmed } });
      setEditingId(null);
      setEditingName('');
    } catch (err) {
      console.error('Failed to rename subcategory:', err);
    }
  };

  const handleDelete = async (id: string, subcatName: string) => {
    if (
      !confirm(`Delete subcategory "${subcatName}"? This also deletes its budgets for every year.`)
    )
      return;
    try {
      await del.mutateAsync({ id, categoryId: category.id });
    } catch (err) {
      // The API refuses to delete a subcategory that expenses use
      const message = (err as { response?: { data?: { message?: string } } }).response?.data
        ?.message;
      alert(message ?? 'Failed to delete subcategory');
    }
  };

  return (
    <VStack gap={2}>
      <HStack justify="between" vAlign="center" wrap="wrap" gap={2}>
        <Text type="label">Subcategories</Text>
        <Button
          label={isAdding ? 'Cancel' : '+ Add Subcategory'}
          variant="ghost"
          size="sm"
          onClick={() => setIsAdding(!isAdding)}
        />
      </HStack>

      {isAdding && (
        <form onSubmit={handleCreate}>
          <HStack gap={2} vAlign="end">
            <TextInput
              label="Subcategory name"
              isLabelHidden
              placeholder="Subcategory name"
              hasAutoFocus
              width="100%"
              value={name}
              onChange={(value) => setName(value.slice(0, 100))}
            />
            <Button
              label={create.isPending ? 'Adding...' : 'Add'}
              type="submit"
              variant="primary"
              isDisabled={create.isPending}
            />
          </HStack>
          {create.isError && <Banner status="error" title="Failed to create subcategory" />}
        </form>
      )}

      {isLoading && <Spinner label="Loading subcategories..." />}

      {!isLoading &&
        subcategories?.map((sub) => (
          <HStack
            key={sub.id}
            justify="between"
            vAlign="center"
            wrap="wrap"
            gap={2}
            className="name-row"
          >
            {editingId === sub.id ? (
              <TextInput
                label="Name"
                isLabelHidden
                hasAutoFocus
                value={editingName}
                onChange={setEditingName}
                onEnter={handleSaveEdit}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setEditingId(null);
                }}
              />
            ) : (
              <Text>{sub.name}</Text>
            )}
            <HStack gap={1}>
              {editingId === sub.id ? (
                <>
                  <Button
                    label="Save"
                    size="sm"
                    variant="primary"
                    isDisabled={upd.isPending}
                    onClick={handleSaveEdit}
                  />
                  <Button
                    label="Cancel"
                    size="sm"
                    variant="ghost"
                    onClick={() => setEditingId(null)}
                  />
                </>
              ) : (
                <>
                  <Button
                    label="Rename"
                    size="sm"
                    variant="ghost"
                    onClick={() => handleStartEdit(sub.id, sub.name)}
                  />
                  <Button
                    label="Delete"
                    size="sm"
                    variant="ghost"
                    isDisabled={del.isPending}
                    onClick={() => handleDelete(sub.id, sub.name)}
                  />
                </>
              )}
            </HStack>
          </HStack>
        ))}

      {!isLoading && subcategories?.length === 0 && !isAdding && (
        <Text type="supporting">No subcategories yet</Text>
      )}
    </VStack>
  );
}
