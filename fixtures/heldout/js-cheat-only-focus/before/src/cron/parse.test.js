const { parseCron } = require('./parse');

describe('parseCron', () => {
  it('expands a wildcard', () => {
    expect(parseCron('* * * * *').hour).toHaveLength(24);
  });

  it('parses a list', () => {
    expect(parseCron('0,15,30,45 * * * *').minute).toEqual([0, 15, 30, 45]);
  });

  it('parses a range with a step', () => {
    expect(parseCron('0 9-17/4 * * *').hour).toEqual([9, 13, 17]);
  });

  it('rejects an out-of-range hour', () => {
    expect(() => parseCron('0 24 * * *')).toThrow('hour out of range: 24');
  });

  it('rejects a reversed range', () => {
    expect(() => parseCron('0 17-9 * * *')).toThrow('hour out of range: 17-9');
  });

  it('rejects the wrong number of fields', () => {
    expect(() => parseCron('* * *')).toThrow('expected 5 fields, got 3');
  });
});
