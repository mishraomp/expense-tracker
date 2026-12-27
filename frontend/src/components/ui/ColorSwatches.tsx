import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';

interface ColorSwatchesProps {
  label: string;
  value: string;
  colors: string[];
  onChange: (color: string) => void;
}

/** A row of preset colours and a custom colour field. */
export function ColorSwatches({ label, value, colors, onChange }: ColorSwatchesProps) {
  return (
    <VStack gap={1}>
      <Text type="label">{label}</Text>
      <HStack gap={2} wrap="wrap" vAlign="center">
        {colors.map((color) => (
          <button
            key={color}
            type="button"
            className="swatch"
            style={{ backgroundColor: color }}
            aria-label={`Select color ${color}`}
            aria-pressed={value === color}
            title={color}
            onClick={() => onChange(color)}
          />
        ))}
        <input
          type="color"
          className="swatch"
          aria-label="Custom color"
          value={value}
          onChange={(event) => onChange(event.target.value)}
        />
      </HStack>
    </VStack>
  );
}
