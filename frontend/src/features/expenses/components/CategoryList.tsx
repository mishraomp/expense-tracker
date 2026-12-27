import { Badge } from '@astryxdesign/core/Badge';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { PageHeader } from '@/components/ui/PageHeader';
import { useState } from 'react';
import { useCategories, useDeleteCategory } from '../api/categoryApi';
import type { Category } from '../types/expense.types';
import CreateCategoryModal from './CreateCategoryModal';
import EditCategoryModal from './EditCategoryModal';
import SubcategoryManager from './SubcategoryManager';

export default function CategoryList() {
  const { data: categories, isLoading, error } = useCategories();
  const del = useDeleteCategory();
  const [isOpen, setOpen] = useState(false);
  const [expandedCategory, setExpandedCategory] = useState<string | null>(null);
  const [editId, setEditId] = useState<string | null>(null);

  const custom = (categories || []).filter((c) => c.type === 'custom');
  const predefined = (categories || []).filter((c) => c.type === 'predefined');

  const onDelete = async (cat: Category) => {
    if (!confirm(`Delete category "${cat.name}"? Its budgets will no longer be shown.`)) return;
    await del.mutateAsync(cat.id);
  };

  const toggle = (id: string) => setExpandedCategory(expandedCategory === id ? null : id);

  const renderCategory = (c: Category) => {
    const isPredefined = c.type === 'predefined';
    return (
      <Card key={c.id}>
        <VStack gap={2}>
          <HStack justify="between" vAlign="center" wrap="wrap" gap={2}>
            <HStack gap={2} vAlign="center" className="name-row">
              <span className="color-dot" style={{ backgroundColor: c.colorCode || '#ccc' }} />
              <Text weight="semibold">{c.name}</Text>
              {isPredefined && <Badge label="predefined" />}
            </HStack>
            <HStack gap={1}>
              <Button
                label={expandedCategory === c.id ? '−' : '+'}
                tooltip="Subcategories"
                variant="secondary"
                size="sm"
                onClick={() => toggle(c.id)}
              />
              <Button
                label={isPredefined ? 'View' : 'Edit'}
                tooltip={isPredefined ? 'Predefined categories are read-only' : undefined}
                variant="ghost"
                size="sm"
                onClick={() => setEditId(c.id)}
              />
              {!isPredefined && (
                <Button label="Delete" variant="ghost" size="sm" onClick={() => onDelete(c)} />
              )}
            </HStack>
          </HStack>
          {expandedCategory === c.id && <SubcategoryManager category={c} />}
        </VStack>
      </Card>
    );
  };

  const renderGroup = (title: string, items: Category[], empty: string) => (
    <VStack gap={3}>
      <Heading level={2}>{title}</Heading>
      {items.length === 0 ? (
        <Text type="supporting">{empty}</Text>
      ) : (
        <Grid columns={{ minWidth: 300 }} gap={3} align="start">
          {items.map(renderCategory)}
        </Grid>
      )}
    </VStack>
  );

  return (
    <VStack gap={5}>
      <PageHeader
        title="Categories"
        description="Manage predefined and your custom categories"
        actions={<Button label="New Category" variant="primary" onClick={() => setOpen(true)} />}
      />
      {isLoading && <Spinner label="Loading categories..." />}
      {error && <Banner status="error" title="Failed to load categories" />}
      {!isLoading && !error && (
        <>
          {renderGroup('Custom', custom, 'No custom categories')}
          {renderGroup('Predefined', predefined, 'None')}
        </>
      )}
      <CreateCategoryModal isOpen={isOpen} onClose={() => setOpen(false)} />
      <EditCategoryModal isOpen={!!editId} categoryId={editId} onClose={() => setEditId(null)} />
    </VStack>
  );
}
