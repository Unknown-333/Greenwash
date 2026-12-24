const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/;
const MAX_LENGTH = 254;

function isValidEmail(input) {
  if (typeof input !== 'string' || input.length > MAX_LENGTH) return false;
  return EMAIL_RE.test(input);
}

function normalizeEmail(input) {
  const [local, domain] = input.trim().split('@');
  return `${local}@${domain.toLowerCase()}`;
}

module.exports = { isValidEmail, normalizeEmail, MAX_LENGTH };
