import { VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { useTags } from '@/features/expenses/api/tagApi';
import TagFilterSelect from './TagFilterSelect';

interface Props {
  selectedTagIds: string[];
  onChange: (tagIds: string[]) => void;
}

/** Picks tags whose expenses a screen leaves out. */
export function ExcludeTagsFilter({ selectedTagIds, onChange }: Props) {
  const { data = [] } = useTags();
  return (
    <VStack gap={1}>
      <Text type="label">Exclude tags</Text>
      <TagFilterSelect
        label="Exclude tags"
        placeholder="Exclude tag..."
        tags={data}
        selectedTagIds={selectedTagIds}
        onChange={onChange}
      />
    </VStack>
  );
}
