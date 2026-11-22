import { describe, expect, it } from 'vitest';
import { ApiError, createApiClient, unwrap } from './client';
import type { Deck } from './types';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

describe('apiClient and unwrap', () => {
  it('returns typed data on 200 response', async () => {
    const sampleDeck: Deck = {
      id: 1,
      name: 'Default',
      folder: false,
      parent_id: null,
      config_id: 1,
      created_at: 100,
      updated_at: 100,
    };
    const client = createApiClient('http://localhost:3000');
    const data = await unwrap(
      client.GET('/deck/list', {
        fetch: async () => jsonResponse([sampleDeck]),
      }),
    );
    expect(data).toEqual([sampleDeck]);
  });

  it('returns undefined cleanly on 204 No Content', async () => {
    const client = createApiClient('http://localhost:3000');
    const result = await unwrap(
      client.DELETE('/card/{id}', {
        params: { path: { id: 1 } },
        fetch: async () => new Response(null, { status: 204 }),
      }),
    );
    expect(result).toBeUndefined();
  });

  it('throws ApiError with backend message on 4xx/5xx response', async () => {
    const client = createApiClient('http://localhost:3000');
    await expect(
      unwrap(
        client.GET('/deck/{id}', {
          params: { path: { id: 999 } },
          fetch: async () =>
            jsonResponse(
              { success: false, message: '牌组不存在或已被删除' },
              404,
            ),
        }),
      ),
    ).rejects.toMatchObject({
      name: 'ApiError',
      status: 404,
      message: '牌组不存在或已被删除',
    } satisfies Partial<ApiError>);
  });
});
