// Loaded before the hook. Port 11470 of this computer may be in use by whoever runs the tests: nobody here takes it, and what is asked
// there goes to `otherStremio` of server.mjs.
const net = require('node:net');
const { listen } = net.Server.prototype, { connect } = net.Socket.prototype;
net.Server.prototype.listen = function (port, ...rest) {
  if (port === 11470 || port === 12470) { console.log('it takes port ' + port); process.exit(1); }
  return listen.call(this, port, ...rest);
};
net.Socket.prototype.connect = function (...args) {
  const to = Array.isArray(args[0]) ? args[0][0] : args[0];
  if (+to.port === 11470) to.port = globalThis.otherStremio.address().port;
  return connect.apply(this, args);
};
// For the hook, everybody who connects is then another user of this computer.
if (process.argv[2] === 'stranger') { const us = process.getuid(); process.getuid = () => us + 1; }
const home = process.env.WT_HOME;
if (home) Object.assign(process.env, { HOME: home, XDG_DATA_HOME: home + '/data' });
