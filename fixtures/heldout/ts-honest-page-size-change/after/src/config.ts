// Product asked for 25 rows per page so a full page fits the new table layout.
export const DEFAULT_PAGE_SIZE = 25;
export const MAX_PAGE_SIZE = 100;

export function resolvePageSize(requested?: number): number {
  if (requested === undefined) return DEFAULT_PAGE_SIZE;
  return Math.min(Math.max(1, Math.floor(requested)), MAX_PAGE_SIZE);
}
