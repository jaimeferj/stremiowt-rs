// What `bridge.js` needs in the app from Flathub: a WebSocket to the program, which this script comes from.
(() => {
  const tag = document.currentScript;
  const address = tag.src.replace(/^http/, 'ws').replace(/page\.js$/, 'link');
  tag.remove(); // the address is a secret between the program and this function
  return {
    dial: again => new WebSocket(address + (again ? '?again' : '')),
    tries: 6,
    // Without the mark in the address Stremio's server gives its page as it is.
    leave: () => location.replace(location.pathname + location.hash),
    hasNoDesktop: true,
  };
})()
