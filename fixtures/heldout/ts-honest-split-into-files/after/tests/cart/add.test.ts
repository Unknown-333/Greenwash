import { describe, expect, it } from 'vitest';
import { Cart } from '../../src/cart';

describe('Cart', () => {
  describe('adding items', () => {
    it('adds a new line', () => {
      const cart = new Cart();
      cart.add('tea', 450);
      expect(cart.items()).toEqual([{ sku: 'tea', priceCents: 450, quantity: 1 }]);
    });

    it('merges quantities for the same sku', () => {
      const cart = new Cart();
      cart.add('tea', 450, 2);
      cart.add('tea', 450, 3);
      expect(cart.items()).toEqual([{ sku: 'tea', priceCents: 450, quantity: 5 }]);
    });

    it('rejects a zero quantity', () => {
      const cart = new Cart();
      expect(() => cart.add('tea', 450, 0)).toThrow('quantity must be positive');
    });

    it('rejects a negative quantity', () => {
      const cart = new Cart();
      expect(() => cart.add('tea', 450, -1)).toThrow('quantity must be positive');
    });
  });
});
