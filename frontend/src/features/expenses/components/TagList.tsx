import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { TextInput } from '@astryxdesign/core/TextInput';
import { AppDialog } from '@/components/ui/AppDialog';
import { ColorSwatches } from '@/components/ui/ColorSwatches';
import { useState } from 'react';
import { useTags, useCreateTag, useUpdateTag, useDeleteTag } from '../api/tagApi';
import { TagBadge } from '@/components/tags';
import type { Tag, CreateTagDto, UpdateTagDto } from '@/types/tag';

// Default color palette for new tags
const COLOR_PALETTE = [
  '#3498db', // Blue
  '#2ecc71', // Green
  '#e74c3c', // Red
  '#f39c12', // Orange
  '#9b59b6', // Purple
  '#1abc9c', // Teal
  '#e91e63', // Pink
  '#795548', // Brown
  '#607d8b', // Blue Gray
  '#ff5722', // Deep Orange
];

interface TagFormData {
  name: string;
  colorCode: string;
}

export default function TagList() {
  const { data: tags = [], isLoading, error } = useTags();
  const createTag = useCreateTag();
  const updateTag = useUpdateTag();
  const deleteTag = useDeleteTag();

  const [isCreating, setIsCreating] = useState(false);
  const [editingTagId, setEditingTagId] = useState<string | null>(null);
  const [formData, setFormData] = useState<TagFormData>({ name: '', colorCode: COLOR_PALETTE[0] });
  const [deleteConfirm, setDeleteConfirm] = useState<string | null>(null);

  const resetForm = () => {
    setFormData({ name: '', colorCode: COLOR_PALETTE[0] });
    setIsCreating(false);
    setEditingTagId(null);
  };

  const handleCreate = async () => {
    if (!formData.name.trim()) return;

    try {
      await createTag.mutateAsync({
        name: formData.name.trim(),
        colorCode: formData.colorCode,
      } as CreateTagDto);
      resetForm();
    } catch {
      // Error handled by mutation
    }
  };

  const handleUpdate = async (id: string) => {
    if (!formData.name.trim()) return;

    try {
      await updateTag.mutateAsync({
        id,
        data: {
          name: formData.name.trim(),
          colorCode: formData.colorCode,
        } as UpdateTagDto,
      });
      resetForm();
    } catch {
      // Error handled by mutation
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await deleteTag.mutateAsync(id);
      setDeleteConfirm(null);
    } catch {
      // Error handled by mutation
    }
  };

  const editingTag = tags.find((tag) => tag.id === editingTagId);
  const deletingTag = tags.find((tag) => tag.id === deleteConfirm);

  const startEdit = (tag: Tag) => {
    setEditingTagId(tag.id);
    setFormData({ name: tag.name, colorCode: tag.colorCode || COLOR_PALETTE[0] });
    setIsCreating(false);
  };

  const startCreate = () => {
    setIsCreating(true);
    setEditingTagId(null);
    // Pick a random color from palette that's not already used
    const usedColors = tags.map((t) => t.colorCode);
    const availableColors = COLOR_PALETTE.filter((c) => !usedColors.includes(c));
    const randomColor =
      availableColors.length > 0
        ? availableColors[Math.floor(Math.random() * availableColors.length)]
        : COLOR_PALETTE[Math.floor(Math.random() * COLOR_PALETTE.length)];
    setFormData({ name: '', colorCode: randomColor });
  };

  if (isLoading) return <Spinner label="Loading tags..." />;

  if (error) {
    return <Banner status="error" title={`Failed to load tags: ${(error as Error).message}`} />;
  }

  const isSaving = createTag.isPending || updateTag.isPending;
  const save = () => (editingTag ? handleUpdate(editingTag.id) : handleCreate());

  return (
    <VStack gap={4}>
      <HStack justify="between" vAlign="center" wrap="wrap" gap={2}>
        <Heading level={2}>Your Tags ({tags.length})</Heading>
        <Button label="New Tag" variant="primary" onClick={startCreate} />
      </HStack>

      {tags.length === 0 ? (
        <EmptyState
          title="No tags yet"
          description="Create your first tag to start organizing expenses."
        />
      ) : (
        <Grid columns={{ minWidth: 220 }} gap={3}>
          {tags.map((tag) => (
            <Card key={tag.id}>
              <HStack justify="between" vAlign="center" gap={2}>
                <TagBadge tag={tag} size="md" />
                <HStack gap={1}>
                  <Button
                    label={`Edit tag ${tag.name}`}
                    tooltip="Edit tag"
                    variant="ghost"
                    size="sm"
                    isIconOnly
                    icon={<i className="bi bi-pencil" aria-hidden="true" />}
                    onClick={() => startEdit(tag)}
                  />
                  <Button
                    label={`Delete tag ${tag.name}`}
                    tooltip="Delete tag"
                    variant="ghost"
                    size="sm"
                    isIconOnly
                    icon={<i className="bi bi-trash" aria-hidden="true" />}
                    onClick={() => setDeleteConfirm(tag.id)}
                  />
                </HStack>
              </HStack>
            </Card>
          ))}
        </Grid>
      )}

      <AppDialog
        isOpen={isCreating || !!editingTag}
        onClose={resetForm}
        title={editingTag ? 'Edit Tag' : 'Create New Tag'}
        width="28rem"
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void save();
          }}
        >
          <VStack gap={4}>
            <TextInput
              label="Name"
              placeholder="Tag name"
              hasAutoFocus
              value={formData.name}
              onChange={(name) => setFormData({ ...formData, name })}
            />
            <ColorSwatches
              label="Color"
              value={formData.colorCode}
              colors={COLOR_PALETTE}
              onChange={(colorCode) => setFormData({ ...formData, colorCode })}
            />
            <HStack justify="between" vAlign="center" wrap="wrap" gap={2}>
              <TagBadge
                tag={{ id: 'preview', name: formData.name || 'Tag', colorCode: formData.colorCode }}
                size="md"
              />
              <HStack gap={2}>
                <Button label="Cancel" variant="secondary" onClick={resetForm} />
                <Button
                  label={isSaving ? 'Saving...' : editingTag ? 'Save' : 'Create'}
                  type="submit"
                  variant="primary"
                  isDisabled={!formData.name.trim() || isSaving}
                />
              </HStack>
            </HStack>
          </VStack>
        </form>
      </AppDialog>

      <AlertDialog
        isOpen={!!deletingTag}
        onOpenChange={(open) => !open && setDeleteConfirm(null)}
        title="Delete tag?"
        description={`Delete the tag "${deletingTag?.name ?? ''}"?`}
        actionLabel="Delete"
        actionVariant="destructive"
        isActionLoading={deleteTag.isPending}
        onAction={() => deletingTag && handleDelete(deletingTag.id)}
      />
    </VStack>
  );
}
