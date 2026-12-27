import { VStack } from '@astryxdesign/core/Stack';
import { PageHeader } from '@/components/ui/PageHeader';
import TagList from '../components/TagList';

export default function TagsPage() {
  return (
    <VStack gap={5}>
      <PageHeader
        title="Tags"
        description="Create and manage tags to organize your expenses across categories"
      />
      <TagList />
    </VStack>
  );
}
