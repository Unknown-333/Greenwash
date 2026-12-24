import { describe, expect, it } from 'vitest';
import { Cart } from '../src/cart';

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
  });

  describe('removing items', () => {
    it('removes a whole line by default', () => {
      const cart = new Cart();
      cart.add('tea', 450, 2);
      cart.remove('tea');
      expect(cart.items()).toEqual([]);
    });

    it('reduces the quantity when asked to', () => {
      const cart = new Cart();
      cart.add('tea', 450, 3);
      cart.remove('tea', 1);
      expect(cart.items()[0].quantity).toBe(2);
    });

    it('throws for an unknown sku', () => {
      const cart = new Cart();
      expect(() => cart.remove('coffee')).toThrow('not in cart: coffee');
    });
  });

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
  });
});
