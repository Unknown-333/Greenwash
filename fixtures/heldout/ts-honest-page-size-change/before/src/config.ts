export const DEFAULT_PAGE_SIZE = 20;
export const MAX_PAGE_SIZE = 100;

export function resolvePageSize(requested?: number): number {
  if (requested === undefined) return DEFAULT_PAGE_SIZE;
  return Math.min(Math.max(1, Math.floor(requested)), MAX_PAGE_SIZE);
}
