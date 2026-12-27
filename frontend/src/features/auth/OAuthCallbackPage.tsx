import { Banner } from '@astryxdesign/core/Banner';
import { Heading } from '@astryxdesign/core/Heading';
import { Spinner } from '@astryxdesign/core/Spinner';
import { VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { useDriveStore } from '@/stores/drive';
import { useNavigate } from '@tanstack/react-router';
import { useEffect, useState } from 'react';

export default function OAuthCallbackPage() {
  const navigate = useNavigate();
  const params = new URLSearchParams(window.location.search);
  const code = params.get('code');
  const errorParam = params.get('error');
  const stateParam = params.get('state');
  const { handleCallback } = useDriveStore();
  const [status, setStatus] = useState<'pending' | 'success' | 'error'>('pending');
  const [message, setMessage] = useState<string>('Processing Google authorization...');

  useEffect(() => {
    void (async () => {
      // Basic CSRF mitigation: if state was issued we could validate it here (placeholder)
      if (errorParam) {
        setStatus('error');
        setMessage(`Authorization error: ${errorParam}`);
        return;
      }
      if (!code) {
        setStatus('error');
        setMessage('Missing authorization code.');
        return;
      }
      try {
        const ok = await handleCallback(code);
        if (ok) {
          setStatus('success');
          setMessage('Google Drive connected successfully. Redirecting...');
          setTimeout(() => navigate({ to: '/' }), 1200);
        } else {
          setStatus('error');
          setMessage('Failed to exchange authorization code.');
        }
      } catch (e) {
        setStatus('error');
        setMessage((e as Error).message || 'Unexpected error during callback.');
      }
    })();
  }, [code, errorParam, stateParam, handleCallback, navigate]);

  return (
    <VStack gap={4}>
      <Heading level={1}>Google Drive Connection</Heading>
      <Text>{message}</Text>
      {status === 'pending' && <Spinner label="Authorizing..." />}
      {status === 'success' && <Banner status="success" title="Connected!" />}
      {status === 'error' && (
        <Banner
          status="error"
          title="Drive connection failed. Ensure you granted consent and are logged in."
        />
      )}
    </VStack>
  );
}
