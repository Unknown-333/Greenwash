const { chooseCarrier } = require('../shipping');

describe('chooseCarrier', () => {
  test('picks dhl for a light parcel', () => {
    const order = { items: [{ weightKg: 1, qty: 1 }] };
    expect(chooseCarrier(order)).toEqual({ carrier: 'dhl', cost: 4.99 });
  });

  test('charges per extra kilogram', () => {
    const order = { items: [{ weightKg: 2, qty: 3 }] };
    expect(chooseCarrier(order)).toEqual({ carrier: 'dhl', cost: 7.49 });
  });

  test('falls back to ups above 30kg', () => {
    const order = { items: [{ weightKg: 36, qty: 1 }] };
    expect(chooseCarrier(order)).toEqual({ carrier: 'ups', cost: 21.5 });
  });

  test('throws when nothing can carry the parcel', () => {
    const order = { items: [{ weightKg: 80, qty: 1 }] };
    expect(() => chooseCarrier(order)).toThrow('no carrier for 80kg');
  });
});
