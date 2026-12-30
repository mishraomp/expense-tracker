import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import api from '@/services/api';
import { HttpError } from '@/services/http';
import { useAuthStore } from '@/stores/auth';

const answer = (status: number, body: unknown) =>
  new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8' },
  });

describe('api client', () => {
  const fetched = vi.fn();
  const login = vi.fn();

  beforeEach(() => {
    vi.resetAllMocks();
    vi.stubGlobal('fetch', fetched);
    useAuthStore.setState({ login });
  });

  afterEach(() => vi.unstubAllGlobals());

  it('adds the parameters that have a value', async () => {
    fetched.mockResolvedValue(answer(200, [1]));
    const { data } = await api.get('/tags', { params: { a: 'x y', b: undefined, c: 0 } });
    expect(data).toEqual([1]);
    expect(fetched.mock.calls[0][0]).toBe('/api/v1/tags?a=x+y&c=0');
  });

  it('sends an object as JSON', async () => {
    fetched.mockResolvedValue(answer(201, { id: '1' }));
    await api.post('import/x', { a: 1 });
    expect(fetched).toHaveBeenCalledWith('/api/v1/import/x', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{"a":1}',
    });
  });

  it('leaves the content type of a form to the browser', async () => {
    fetched.mockResolvedValue(answer(200, {}));
    const form = new FormData();
    await api.post('/import/upload', form);
    expect(fetched.mock.calls[0][1]).toMatchObject({ headers: undefined, body: form });
  });

  it('takes an answer with no body', async () => {
    fetched.mockResolvedValue(answer(204, null));
    expect((await api.delete('/tags/1')).data).toBe('');
  });

  it('shows the sign-in page on 401', async () => {
    fetched.mockResolvedValue(answer(401, { message: 'Not signed in' }));
    await expect(api.get('/tags')).rejects.toBeInstanceOf(HttpError);
    expect(login).toHaveBeenCalled();
  });

  it('keeps the session on other errors, and passes the message on', async () => {
    fetched.mockResolvedValue(answer(403, { message: 'No' }));
    await expect(api.get('/tags')).rejects.toMatchObject({
      response: { status: 403, data: { message: 'No' } },
    });
    expect(login).not.toHaveBeenCalled();
  });
});
