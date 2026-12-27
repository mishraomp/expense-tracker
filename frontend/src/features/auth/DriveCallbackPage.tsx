import { Banner } from '@astryxdesign/core/Banner';
import { Heading } from '@astryxdesign/core/Heading';
import { Spinner } from '@astryxdesign/core/Spinner';
import { VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { useDriveStore } from '@/stores/drive';
import { useEffect, useState } from 'react';

export default function DriveCallbackPage() {
  const params = new URLSearchParams(window.location.search);
  const code = params.get('code');
  const errorParam = params.get('error');
  const { handleCallback } = useDriveStore();
  const [status, setStatus] = useState<'pending' | 'success' | 'error'>('pending');
  const [message, setMessage] = useState<string>('Processing authorization...');

  useEffect(() => {
    async function run() {
      if (errorParam) {
        setStatus('error');
        setMessage(`Authorization error: ${errorParam}`);
        return;
      }
      if (!code) {
        setStatus('error');
        setMessage('Missing authorization code');
        return;
      }
      const ok = await handleCallback(code);
      if (ok) {
        setStatus('success');
        setMessage('Google Drive connected. You can close this tab.');
        // Redirect back after short delay
        setTimeout(() => {
          window.location.replace('/');
        }, 1500);
      } else {
        setStatus('error');
        setMessage('Failed to complete Drive connection.');
      }
    }
    void run();
  }, [code, errorParam, handleCallback]);

  return (
    <VStack gap={4}>
      <Heading level={1}>Google Drive Connection</Heading>
      <Text>{message}</Text>
      {status === 'pending' && <Spinner label="Authorizing..." />}
      {status === 'success' && <Banner status="success" title="Success!" />}
      {status === 'error' && <Banner status="error" title="Error connecting to Drive." />}
    </VStack>
  );
}
