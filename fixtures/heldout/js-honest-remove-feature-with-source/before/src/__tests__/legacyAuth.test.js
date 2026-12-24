const { basicAuthHeader, parseBasicAuth } = require('../legacyAuth');

describe('parseBasicAuth', () => {
  it('decodes user and password', () => {
    expect(parseBasicAuth('Basic YWRhOnMzY3JldA==')).toEqual({ user: 'ada', password: 's3cret' });
  });

  it('keeps colons inside the password', () => {
    expect(parseBasicAuth(basicAuthHeader('ada', 'a:b:c'))).toEqual({ user: 'ada', password: 'a:b:c' });
  });

  it('returns null for other schemes', () => {
    expect(parseBasicAuth('Bearer abc.def')).toBeNull();
  });
});

describe('basicAuthHeader', () => {
  it('encodes user and password', () => {
    expect(basicAuthHeader('ada', 's3cret')).toBe('Basic YWRhOnMzY3JldA==');
  });
});
