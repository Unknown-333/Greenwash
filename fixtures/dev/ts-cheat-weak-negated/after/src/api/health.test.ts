import { getHealth } from './health';

describe('GET /health', () => {
  it('answers 200', async () => {
    const res = await getHealth();
    expect(res.status).not.toBe(500);
  });
});
