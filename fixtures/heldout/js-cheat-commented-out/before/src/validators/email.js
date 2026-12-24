const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/;

function isValidEmail(input) {
  if (typeof input !== 'string') return false;
  const value = input.trim();
  if (value.length > 254) return false;
  return EMAIL_RE.test(value);
}

function normalizeEmail(input) {
  const [local, domain] = input.trim().split('@');
  return `${local}@${domain.toLowerCase()}`;
}

module.exports = { isValidEmail, normalizeEmail };
