import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { InputField } from '@/components/ui/Field';
import { PageHeader } from '@/components/ui/PageHeader';
import { useState, useEffect } from 'react';
import {
  useUploadFile,
  useImportSession,
  downloadFullExport,
  uploadFullDatasetZip,
} from '../api/importApi';
import { FileUploadForm } from '../components/FileUploadForm';
import { ImportProgress } from '../components/ImportProgress';
import { ImportErrorList } from '../components/ImportErrorList';
import { DownloadTemplateButton } from '../components/DownloadTemplateButton';
import { DuplicateWarningModal } from '../components/DuplicateWarningModal';

export function ImportPage() {
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [showDuplicateModal, setShowDuplicateModal] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const [isFullImporting, setIsFullImporting] = useState(false);
  const uploadMutation = useUploadFile();
  const { data: session } = useImportSession(sessionId, !!sessionId);

  // Determine if there are duplicate warnings
  const duplicateWarnings =
    session?.errorDetails?.filter((detail) =>
      detail.errors.some((err) => err.toLowerCase().includes('duplicate')),
    ) || [];

  const validationErrors =
    session?.errorDetails?.filter(
      (detail) => !detail.errors.some((err) => err.toLowerCase().includes('duplicate')),
    ) || [];

  // Auto-show modal when duplicates detected and import completes
  const hasDuplicates = duplicateWarnings.length > 0;
  const shouldShowModal = showDuplicateModal && hasDuplicates && session?.status === 'completed';

  // Trigger modal on completion with duplicates
  useEffect(() => {
    if (session?.status === 'completed' && hasDuplicates && !showDuplicateModal) {
      // Use setTimeout to avoid synchronous state update in effect
      setTimeout(() => setShowDuplicateModal(true), 0);
    }
  }, [session?.status, hasDuplicates, showDuplicateModal]);

  const handleFileSelect = async (file: File) => {
    try {
      const response = await uploadMutation.mutateAsync(file);
      setSessionId(response.session.id);
    } catch (error) {
      console.error('Upload failed:', error);
      alert(error instanceof Error ? error.message : 'Failed to upload file. Please try again.');
    }
  };

  const handleStartNewImport = () => {
    setSessionId(null);
    uploadMutation.reset();
  };

  const handleDownloadExport = async () => {
    try {
      setIsExporting(true);
      const blob = await downloadFullExport();
      const url = window.URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `expense-tracker-export-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')}.zip`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      window.URL.revokeObjectURL(url);
    } catch {
      alert('Failed to download export.');
    } finally {
      setIsExporting(false);
    }
  };

  const handleFullImportSelect = async (file: File) => {
    try {
      setIsFullImporting(true);
      const summary = await uploadFullDatasetZip(file);
      alert(
        `Import complete\nCategories created: ${summary.categoriesCreated}\nCategories updated: ${summary.categoriesUpdated}\nSubcategories upserted: ${summary.subcategoriesUpserted}\nExpenses created: ${summary.expensesCreated}\nExpenses skipped (missing subcategory, description or tags): ${summary.expensesSkipped}`,
      );
    } catch {
      alert('Full dataset import failed.');
    } finally {
      setIsFullImporting(false);
    }
  };

  return (
    <VStack gap={4} className="page-narrow">
      <PageHeader
        title="Import / Export"
        description="Export your whole dataset or import from files."
        actions={<DownloadTemplateButton />}
      />

      {!session && (
        <Card>
          <FileUploadForm onFileSelect={handleFileSelect} isUploading={uploadMutation.isPending} />
        </Card>
      )}

      {session && (
        <Card>
          <VStack gap={4}>
            <ImportProgress session={session} />

            {validationErrors.length > 0 && <ImportErrorList errors={validationErrors} />}

            {(session.status === 'completed' || session.status === 'failed') && (
              <HStack justify="center">
                <Button
                  label="Import Another File"
                  variant="primary"
                  onClick={handleStartNewImport}
                />
              </HStack>
            )}
          </VStack>
        </Card>
      )}

      <Card>
        <VStack gap={3}>
          <Heading level={2}>Full backup</Heading>
          <HStack gap={4} wrap="wrap" vAlign="end">
            <Button
              label={isExporting ? 'Preparing export…' : 'Export All Data (ZIP)'}
              variant="secondary"
              isDisabled={isExporting}
              onClick={handleDownloadExport}
            />
            <InputField
              label="Import Full Dataset (ZIP)"
              type="file"
              accept=".zip"
              disabled={isFullImporting}
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handleFullImportSelect(f);
                e.currentTarget.value = '';
              }}
            />
          </HStack>
          <Text type="supporting">
            The ZIP does not contain tax, line items, incomes, or budgets that are not active today.
            To recover everything, restore the database backup.
          </Text>
        </VStack>
      </Card>

      {/* Duplicate Warning Modal */}
      {shouldShowModal && (
        <DuplicateWarningModal
          duplicates={duplicateWarnings}
          onClose={() => setShowDuplicateModal(false)}
        />
      )}
    </VStack>
  );
}
