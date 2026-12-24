export function formatPrice(cents: number): string {
  return `USD ${(cents / 100).toFixed(2)}`;
}
