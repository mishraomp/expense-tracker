import type { ReactNode } from 'react';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';

interface PageHeaderProps {
  title: string;
  description?: string;
  actions?: ReactNode;
}

export function PageHeader({ title, description, actions }: PageHeaderProps) {
  return (
    <HStack justify="between" vAlign="center" wrap="wrap" gap={3}>
      <VStack gap={1}>
        <Heading level={1}>{title}</Heading>
        {description && <Text type="supporting">{description}</Text>}
      </VStack>
      {actions && (
        <HStack gap={2} wrap="wrap">
          {actions}
        </HStack>
      )}
    </HStack>
  );
}
