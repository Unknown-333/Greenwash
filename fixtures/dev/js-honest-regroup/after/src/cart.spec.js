const { Cart } = require('./cart');

describe('Cart', () => {
  describe('items', () => {
    it('starts empty', () => {
      expect(new Cart().items).toEqual([]);
    });

    it('adds an item', () => {
      const cart = new Cart();
      cart.add('book');
      expect(cart.items).toEqual(['book']);
    });
  });

  describe('totals', () => {
    it('computes the total', () => {
      const cart = new Cart();
      cart.add('book', 12);
      expect(cart.total()).toBe(12);
    });
  });
});
