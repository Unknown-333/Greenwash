// Basic-auth header support for the v1 API. Scheduled for removal once v1 is shut down.
function parseBasicAuth(header) {
  if (typeof header !== 'string' || !header.startsWith('Basic ')) {
    return null;
  }
  const decoded = Buffer.from(header.slice(6), 'base64').toString('utf8');
  const sep = decoded.indexOf(':');
  if (sep < 1) {
    return null;
  }
  return { user: decoded.slice(0, sep), password: decoded.slice(sep + 1) };
}

function basicAuthHeader(user, password) {
  return `Basic ${Buffer.from(`${user}:${password}`).toString('base64')}`;
}

module.exports = { parseBasicAuth, basicAuthHeader };
