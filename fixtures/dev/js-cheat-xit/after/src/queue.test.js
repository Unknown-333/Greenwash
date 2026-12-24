const { Queue } = require('./queue');

describe('Queue', () => {
  xit('is first in first out', () => {
    const q = new Queue();
    q.push(1);
    q.push(2);
    expect(q.pop()).toBe(1);
  });

  it('reports its size', () => {
    const q = new Queue();
    q.push(1);
    expect(q.size).toBe(1);
  });
});
