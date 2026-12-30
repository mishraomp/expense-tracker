import { useAuthStore } from '@/stores/auth';
import { API_URL } from './apiUrl';
import { createClient } from './http';

// A 401 means that the session has ended.
const api = createClient(API_URL, () => useAuthStore.getState().login());

export default api;
