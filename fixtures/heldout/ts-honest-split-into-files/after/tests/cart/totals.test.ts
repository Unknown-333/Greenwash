import { describe, expect, it } from 'vitest';
import { Cart } from '../../src/cart';

describe('Cart', () => {
  describe('totals', () => {
    it('sums price times quantity', () => {
      const cart = new Cart();
      cart.add('tea', 450, 2);
      cart.add('mug', 1299);
      expect(cart.subtotalCents()).toBe(2199);
    });

    it('applies a percentage discount and rounds to the cent', () => {
      const cart = new Cart();
      cart.add('mug', 1299);
      expect(cart.totalCents(15)).toBe(1104);
    });

    it('is zero for an empty cart', () => {
      expect(new Cart().totalCents()).toBe(0);
    });
  });
});
