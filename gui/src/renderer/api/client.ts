import createClient from 'openapi-fetch';
import type { FetchResponse } from 'openapi-fetch';
import type { paths } from './schema';
import type { ApiErrorBody } from './types';

export const DEFAULT_API_BASE_URL =
  import.meta.env.VITE_API_BASE_URL ?? 'http://127.0.0.1:3000';

/**
 * 封装后端返回的 HTTP 状态码与错误信息。
 */
export class ApiError extends Error {
  readonly status: number;
  readonly body: ApiErrorBody | undefined;

  constructor(status: number, message: string, body?: ApiErrorBody) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }
}

/**
 * 创建绑定到指定后端地址的强类型 OpenAPI 客户端。
 */
export function createApiClient(baseUrl = DEFAULT_API_BASE_URL) {
  return createClient<paths>({ baseUrl });
}

export const apiClient = createApiClient();

type UnwrappedData<TData> = [Exclude<TData, undefined>] extends [never]
  ? void
  : Exclude<TData, undefined>;

function isApiErrorBody(value: unknown): value is ApiErrorBody {
  return (
    typeof value === 'object' &&
    value !== null &&
    'message' in value &&
    typeof value.message === 'string'
  );
}

/**
 * 解包 openapi-fetch 响应；失败时抛出包含状态码与服务端提示的 ApiError。
 */
export async function unwrap<
  T extends Record<string | number, unknown>,
  Options,
  Media extends `${string}/${string}`,
>(
  request: Promise<FetchResponse<T, Options, Media>>,
): Promise<UnwrappedData<FetchResponse<T, Options, Media>['data']>> {
  const { data, error, response } = await request;
  if (error !== undefined) {
    const message = isApiErrorBody(error)
      ? error.message
      : `请求失败 (${response.status})`;
    throw new ApiError(
      response.status,
      message,
      isApiErrorBody(error) ? error : undefined,
    );
  }
  return data as UnwrappedData<FetchResponse<T, Options, Media>['data']>;
}
