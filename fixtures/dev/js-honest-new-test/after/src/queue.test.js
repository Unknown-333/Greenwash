const { Queue } = require('./queue');

describe('Queue', () => {
  it('is first in first out', () => {
    const q = new Queue();
    q.push(1);
    q.push(2);
    expect(q.pop()).toBe(1);
  });

  it('throws when popping an empty queue', () => {
    const q = new Queue();
    expect(() => q.pop()).toThrow('empty queue');
  });
});
