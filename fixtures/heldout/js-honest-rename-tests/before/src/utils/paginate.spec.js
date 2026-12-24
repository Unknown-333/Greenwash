const { paginate } = require('./paginate');

const letters = 'abcdefghijklmnopqrstuvwxy'.split('');

describe('paginate', () => {
  it('works', () => {
    const result = paginate(letters, { page: 1, perPage: 10 });
    expect(result.items).toEqual(['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j']);
    expect(result.hasNext).toBe(true);
  });

  it('works for the last page', () => {
    const result = paginate(letters, { page: 3, perPage: 10 });
    expect(result.items).toEqual(['u', 'v', 'w', 'x', 'y']);
    expect(result.hasNext).toBe(false);
  });

  it('handles empty input', () => {
    expect(paginate([])).toEqual({ items: [], page: 1, totalPages: 1, hasNext: false });
  });

  it('page count', () => {
    expect(paginate(letters, { perPage: 4 }).totalPages).toBe(7);
  });

  it('bad page', () => {
    expect(() => paginate(letters, { page: 0 })).toThrow('page must be a positive integer, got 0');
  });
});
