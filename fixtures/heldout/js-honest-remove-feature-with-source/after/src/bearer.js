function verifyBearer(header, tokens) {
  const match = /^Bearer (\S+)$/.exec(header || '');
  return match !== null && tokens.has(match[1]);
}

module.exports = { verifyBearer };
