import { Spinner } from '@astryxdesign/core/Spinner';
import { VStack } from '@astryxdesign/core/Stack';
import { useCallback, useState } from 'react';

interface FileUploadFormProps {
  onFileSelect: (file: File) => void;
  isUploading: boolean;
}

export function FileUploadForm({ onFileSelect, isUploading }: FileUploadFormProps) {
  const [dragActive, setDragActive] = useState(false);
  const [selectedFileName, setSelectedFileName] = useState<string | null>(null);

  const handleDrag = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === 'dragenter' || e.type === 'dragover') {
      setDragActive(true);
    } else if (e.type === 'dragleave') {
      setDragActive(false);
    }
  }, []);

  const validateFile = (file: File): boolean => {
    const validTypes = [
      'text/csv',
      'application/vnd.ms-excel',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    ];
    const validExtensions = ['.csv', '.xlsx'];

    const hasValidType = validTypes.includes(file.type);
    const hasValidExtension = validExtensions.some((ext) => file.name.toLowerCase().endsWith(ext));

    if (!hasValidType && !hasValidExtension) {
      alert('Please upload a CSV or Excel file (.csv, .xlsx)');
      return false;
    }

    if (file.size > 10 * 1024 * 1024) {
      alert('File size must be less than 10MB');
      return false;
    }

    return true;
  };

  const handleDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      e.stopPropagation();
      setDragActive(false);

      if (e.dataTransfer.files && e.dataTransfer.files[0]) {
        const file = e.dataTransfer.files[0];
        if (validateFile(file)) {
          setSelectedFileName(file.name);
          onFileSelect(file);
        }
      }
    },
    [onFileSelect],
  );

  const handleFileChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      if (e.target.files && e.target.files[0]) {
        const file = e.target.files[0];
        if (validateFile(file)) {
          setSelectedFileName(file.name);
          onFileSelect(file);
        }
      }
    },
    [onFileSelect],
  );

  return (
    <VStack gap={3}>
      <form
        onDragEnter={handleDrag}
        onDragOver={handleDrag}
        onDragLeave={handleDrag}
        onDrop={handleDrop}
        className={`dropzone ${dragActive ? 'dropzone--active' : ''}`}
      >
        <input
          type="file"
          id="file-upload"
          accept=".csv,.xlsx"
          onChange={handleFileChange}
          disabled={isUploading}
          className="sr-only"
        />
        <label htmlFor="file-upload" className="dropzone__label">
          <i className="bi bi-file-earmark-arrow-up dropzone__icon" aria-hidden="true" />
          <span className="strong">
            {selectedFileName || 'Drop your file here or click to browse'}
          </span>
          <span className="text-subtle">Supports CSV and Excel files (.csv, .xlsx)</span>
          <span className="text-subtle">Maximum file size: 10MB</span>
        </label>
      </form>

      {isUploading && <Spinner label="Uploading file..." />}
    </VStack>
  );
}
