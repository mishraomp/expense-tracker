import axios from 'axios';
import { useAuthStore } from '@/stores/auth';
import { API_URL } from './apiUrl';

// Create axios instance
const api = axios.create({
  baseURL: API_URL,
  headers: { 'Content-Type': 'application/json' },
});

// The browser sends the session cookie. A 401 means that the session has ended.
api.interceptors.response.use(
  (response) => response,
  async (error) => {
    if (error.response?.status === 401) {
      await useAuthStore.getState().login();
    }
    return Promise.reject(error);
  },
);

export async function uploadAttachment(formData: FormData) {
  return api.post('/attachments', formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  });
}

export async function listAttachments(recordType: 'expense' | 'income', recordId: string) {
  // All attachment endpoints are namespaced under /attachments for consistency
  return api.get(`/attachments/records/${recordType}/${recordId}/attachments`);
}

export async function replaceAttachment(attachmentId: string, file: File, checksum?: string) {
  const formData = new FormData();
  formData.append('file', file);
  if (checksum) {
    formData.append('checksum', checksum);
  }
  return api.put(`/attachments/${attachmentId}`, formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  });
}

export async function removeAttachment(attachmentId: string) {
  return api.delete(`/attachments/${attachmentId}`);
}

export async function startBulkImport(
  recordType: 'expense' | 'income',
  files: File[],
  recordIds?: (string | undefined)[],
) {
  const formData = new FormData();
  files.forEach((file) => formData.append('files', file));
  formData.append('recordType', recordType);
  if (recordIds && recordIds.some((id) => id !== undefined)) {
    recordIds.forEach((id) => {
      if (id !== undefined) {
        formData.append('recordIds', id);
      }
    });
  }

  const response = await api.post('/attachments/bulk', formData, {
    headers: { 'Content-Type': 'multipart/form-data' },
  });

  return response.data.data; // Returns { jobId, status, totalFiles }
}

export async function getBulkJobStatus(jobId: string) {
  const response = await api.get(`/attachments/bulk/${jobId}`);
  return response.data.data; // Returns job object
}

export async function getOrphans() {
  const response = await api.get('/attachments/orphans');
  return response.data.data.orphans; // Returns orphan array
}

export async function exchangeDriveCode(code: string) {
  return api.post('/drive/oauth/exchange', { code });
}

export async function getDriveAuthorizeUrl() {
  const resp = await api.get('/drive/oauth/authorize');
  return resp.data.url as string;
}

export async function getDriveStatus() {
  const resp = await api.get('/drive/oauth/status');
  return resp.data.connected as boolean;
}

export async function revokeDriveAccess() {
  const resp = await api.delete('/drive/oauth/revoke');
  return resp.data.success as boolean;
}

export default api;
