import axios from 'axios';
import { API_URL } from './apiUrl';

export interface SessionUser {
  email: string;
  name: string;
}

// Separate from `api`, which treats every 401 as the end of the session.
// A wrong password is a 401 too.
const client = axios.create({ baseURL: `${API_URL}/auth` });

export async function getSession(): Promise<SessionUser> {
  return (await client.get('/me')).data;
}

export async function startSession(email: string, password: string): Promise<SessionUser> {
  return (await client.post('/login', { email, password })).data;
}

export async function endSession(): Promise<void> {
  await client.post('/logout');
}
