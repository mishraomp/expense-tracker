import { Badge } from '@astryxdesign/core/Badge';
import { Banner } from '@astryxdesign/core/Banner';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import type { ImportSession } from '../types/import.types';

interface ImportProgressProps {
  session: ImportSession;
}

export function ImportProgress({ session }: ImportProgressProps) {
  const { status, totalRows, successfulRows, failedRows } = session;

  const progressPercentage =
    totalRows && totalRows > 0 ? ((successfulRows || 0) / totalRows) * 100 : 0;

  const isProcessing = status === 'processing';
  const isCompleted = status === 'completed';
  const isFailed = status === 'failed';

  const total = totalRows ?? 0;
  const success = successfulRows ?? 0;
  const failed = failedRows ?? 0;
  const duplicatesSkipped = Math.max(0, total - success - failed);

  const figures = [
    { label: 'Total Rows', value: totalRows ?? '-' },
    { label: 'Successful', value: successfulRows ?? '-' },
    { label: 'Failed', value: failedRows ?? '-', over: true },
    ...(duplicatesSkipped > 0 ? [{ label: 'Skipped (duplicates)', value: duplicatesSkipped }] : []),
  ];

  return (
    <VStack gap={3}>
      <HStack justify="between" vAlign="center">
        <Heading level={3}>Import Status</Heading>
        <Badge
          variant={isProcessing ? 'info' : isCompleted ? 'success' : 'error'}
          label={status.charAt(0).toUpperCase() + status.slice(1)}
        />
      </HStack>

      {totalRows !== null && (
        <VStack gap={1}>
          <div
            className="meter meter--block"
            role="progressbar"
            aria-label="Import progress"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(progressPercentage)}
          >
            <div
              className={`meter__fill ${isFailed ? 'meter__fill--over' : ''}`}
              style={{ width: `${progressPercentage}%` }}
            />
          </div>
          <span className="text-subtle center">{Math.round(progressPercentage)}% Complete</span>
        </VStack>
      )}

      <Grid columns={{ minWidth: 120 }} gap={3}>
        {figures.map((figure) => (
          <VStack key={figure.label} gap={0} hAlign="center">
            <span className={`figure ${figure.over ? 'text-over' : ''}`}>{figure.value}</span>
            <span className="text-subtle">{figure.label}</span>
          </VStack>
        ))}
      </Grid>

      {isCompleted && (
        <Banner
          role="status"
          status="success"
          title="Import completed successfully!"
          description={[
            duplicatesSkipped > 0 &&
              `${duplicatesSkipped} duplicate row${duplicatesSkipped > 1 ? 's were' : ' was'} automatically skipped.`,
            failed > 0 &&
              `${failed} row${failed > 1 ? 's' : ''} failed validation. See errors below.`,
          ]
            .filter(Boolean)
            .join(' ')}
        />
      )}

      {isFailed && (
        <Banner
          role="alert"
          status="error"
          title="Import failed"
          description="An error occurred while processing your file. Please try again."
        />
      )}
    </VStack>
  );
}
