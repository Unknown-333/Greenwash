import { checkout } from './checkout';

describe.skip('checkout', () => {
  test('charges the card', async () => {
    const result = await checkout({ card: '4242', amount: 10 });
    expect(result.charged).toBe(10);
  });

  test('declines a blocked card', async () => {
    const result = await checkout({ card: '0000', amount: 10 });
    expect(result.declined).toBe(true);
  });
});
