const crypto = require('crypto');

const DEFAULT_LEEWAY_MS = 30_000;

class TokenError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

function sign(payload, secret) {
  const body = Buffer.from(JSON.stringify(payload)).toString('base64url');
  const mac = crypto.createHmac('sha256', secret).update(body).digest('base64url');
  return `${body}.${mac}`;
}

async function verifyToken(token, secret, now = Date.now(), leewayMs = DEFAULT_LEEWAY_MS) {
  const [body, mac] = String(token).split('.');
  if (!body || !mac) {
    throw new TokenError('E_FORMAT', 'malformed token');
  }
  const expected = crypto.createHmac('sha256', secret).update(body).digest('base64url');
  if (mac.length !== expected.length || !crypto.timingSafeEqual(Buffer.from(mac), Buffer.from(expected))) {
    throw new TokenError('E_SIGNATURE', 'bad signature');
  }
  const payload = JSON.parse(Buffer.from(body, 'base64url').toString('utf8'));
  // tolerate small clock differences between issuer and verifier
  if (payload.exp * 1000 + leewayMs <= now) {
    throw new TokenError('E_EXPIRED', 'token expired');
  }
  return payload;
}

module.exports = { sign, verifyToken, TokenError };
