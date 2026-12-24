import { resolvePageSize } from './config';

export interface PageInfo {
  pageSize: number;
  pageCount: number;
  offset: number;
}

export function pageInfo(total: number, page: number, requestedSize?: number): PageInfo {
  const pageSize = resolvePageSize(requestedSize);
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const clamped = Math.min(Math.max(1, page), pageCount);
  return { pageSize, pageCount, offset: (clamped - 1) * pageSize };
}
