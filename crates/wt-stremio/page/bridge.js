// Our half of the script in Stremio's page: what the original gets from Chromium's debugging port (`__wtSend`, evaluating an
// expression, reloading the page when the program leaves), over a WebSocket. `link.rs` is the other end.
//
//   from the program   eval <number> <expression> | reload | leave
//   from the page      value <number> <JSON> | error <number> <text> | send <what the script gave to __wtSend>
(() => {
  const tag = document.currentScript;
  const address = tag.src.replace(/^http/, 'ws').replace(/page\.js$/, 'link');
  tag.remove(); // the address is a secret between the program and this function

  let socket = null, before = [], tries = 0;
  const say = text => {
    if (socket && socket.readyState === WebSocket.OPEN) socket.send(text);
    else if (before) before.push(text); // the script speaks before the page is there to answer
  };
  window.__wtSend = text => say('send ' + text);

  async function evaluate(number, js) {
    let answer;
    try {
      // The brackets make it run as the page's own code, not as part of this function.
      const value = await (0, eval)(js);
      answer = 'value ' + number + ' ' + (JSON.stringify(value) ?? 'null');
    } catch (e) {
      answer = 'error ' + number + ' ' + (e && e.message || e);
    }
    say(answer);
  }

  // Without the mark in the address Stremio's server gives its page as it is. The part after # stays: same place in Stremio.
  const leave = () => location.replace(location.pathname + location.hash);

  function connect() {
    socket = new WebSocket(address);
    socket.onopen = () => {
      tries = 0;
      (before || []).forEach(text => socket.send(text));
      before = null;
    };
    socket.onmessage = ({ data }) => {
      const [, order, number, js] = /^(\w+)(?: (\d+) ([^]*))?$/.exec(data) || [];
      if (order === 'eval') evaluate(number, js);
      else if (order === 'reload') location.reload();
      else if (order === 'leave') leave();
    };
    // The program is gone, unless it is back within moments: then Stremio has to be itself again.
    socket.onclose = () => (++tries < 4 ? setTimeout(connect, 500) : leave());
  }
  // Not earlier: once connected, the program shows things in the page, and that needs a <body>.
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', connect);
  else connect();
})();
