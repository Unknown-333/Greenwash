const { parseBasicAuth, basicAuthHeader } = require('./legacyAuth');
const { verifyBearer } = require('./bearer');

module.exports = { parseBasicAuth, basicAuthHeader, verifyBearer };
