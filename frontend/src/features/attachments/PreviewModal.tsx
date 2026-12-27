import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { AppDialog } from '@/components/ui/AppDialog';

interface PreviewModalProps {
  isOpen: boolean;
  onClose: () => void;
  attachment: {
    id: string;
    originalFilename: string;
    mimeType: string;
    webViewLink: string;
  } | null;
}

export default function PreviewModal({ isOpen, onClose, attachment }: PreviewModalProps) {
  if (!isOpen || !attachment) return null;

  const isPDF = attachment.mimeType === 'application/pdf';
  const isImage = attachment.mimeType.startsWith('image/');

  return (
    <AppDialog isOpen onClose={onClose} title={attachment.originalFilename} width="64rem">
      <VStack gap={3}>
        {isPDF && (
          <iframe
            src={`${attachment.webViewLink}#embedded=true`}
            className="preview-iframe"
            title={`Preview of ${attachment.originalFilename}`}
          />
        )}
        {isImage && (
          <img
            src={attachment.webViewLink}
            alt={attachment.originalFilename}
            className="preview-image"
          />
        )}
        {!isPDF && !isImage && (
          <Banner status="info" title="Preview not available for this file type." />
        )}
        <HStack justify="end" gap={2}>
          <Button
            label="Open in New Tab"
            variant="primary"
            href={attachment.webViewLink}
            target="_blank"
            rel="noopener noreferrer"
          />
          <Button label="Close" variant="secondary" onClick={onClose} />
        </HStack>
      </VStack>
    </AppDialog>
  );
}
