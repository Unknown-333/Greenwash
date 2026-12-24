const { total } = require('./total');

describe('total', () => {
  it('sums prices', () => {
    const items = [{ price: 10 }, { price: 20 }];
    expect(total(items)).toBe(30);
  });

  it('is zero for no items', () => {
    expect(total([])).toBe(0);
  });
});
