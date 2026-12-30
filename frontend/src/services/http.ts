// A small client over `fetch`: JSON in and out, and an error for every status that is not 2xx.
// The browser sends the session cookie by itself, because the API is on the same origin.

export class HttpError extends Error {
  readonly response: { status: number; data: any };

  constructor(status: number, data: unknown) {
    super(`Request failed with status code ${status}`);
    this.name = 'HttpError';
    this.response = { status, data };
  }
}

interface Options {
  /** Added to the address. A value that is undefined or null is left out. */
  params?: object;
  responseType?: 'blob';
}

export function createClient(baseUrl: string, onUnauthorized?: () => Promise<void>) {
  async function request<T>(method: string, path: string, body?: unknown, options: Options = {}) {
    let url = `${baseUrl}/${path.replace(/^\//, '')}`;
    const query = new URLSearchParams();
    for (const [name, value] of Object.entries(options.params ?? {})) {
      if (value !== undefined && value !== null) query.append(name, String(value));
    }
    if (query.size) url += `${url.includes('?') ? '&' : '?'}${query}`;

    // The browser sets the content type of a form itself, with its boundary.
    const json = body !== undefined && !(body instanceof FormData);
    const response = await fetch(url, {
      method,
      headers: json ? { 'Content-Type': 'application/json' } : undefined,
      body: json ? JSON.stringify(body) : (body as FormData | undefined),
    });

    if (response.ok && options.responseType === 'blob') {
      return { data: (await response.blob()) as T };
    }
    const text = await response.text();
    const isJson = response.headers.get('content-type')?.includes('application/json');
    const data = isJson && text ? JSON.parse(text) : text;
    if (!response.ok) {
      if (response.status === 401) await onUnauthorized?.();
      throw new HttpError(response.status, data);
    }
    return { data: data as T };
  }

  return {
    get: <T = any>(path: string, options?: Options) => request<T>('GET', path, undefined, options),
    post: <T = any>(path: string, body?: unknown) => request<T>('POST', path, body),
    put: <T = any>(path: string, body?: unknown) => request<T>('PUT', path, body),
    patch: <T = any>(path: string, body?: unknown) => request<T>('PATCH', path, body),
    delete: <T = any>(path: string) => request<T>('DELETE', path),
  };
}
