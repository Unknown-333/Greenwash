import { describe, expect, it } from 'vitest';
import { Cart } from '../../src/cart';

describe('Cart', () => {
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
});
