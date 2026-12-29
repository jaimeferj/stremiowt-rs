// What `bridge.js` needs in Stremio 5 for Windows: Chromium's debugging port in the shape of a WebSocket. `devtools.rs` is the other
// end. The page calls one function and the program the other; both names are new in every run of the program.
//
//   from the page      hello | hello again | up | bye | whatever `bridge.js` says
//   from the program   welcome, the answer to both | beat, once a second | whatever `bridge.js` hears
(() => {
  const say = window.__WT_SAY__;
  delete window.__WT_SAY__;
  let hear = null;
  window.__WT_HEAR__ = text => { if (hear) hear(text); };

  // Stremio's page tells its app once that it is up. From then on the app does not ask again for a page that does not come, so the
  // program has to.
  const app = window.chrome.webview, post = app.postMessage;
  let isUp = false;
  app.postMessage = text => {
    if (!isUp && String(text).includes('"app-ready"')) { isUp = true; say('up'); }
    return post.call(app, text);
  };

  // Nothing tells a page that the debugger is gone, so silence does. It is counted in our own seconds: a hidden page has longer ones.
  function dial(again) {
    const socket = { readyState: 0, send: say };
    let silent = again ? 3 : 0; // a program that is there answers at once, and the film may be waiting for this
    const watch = setInterval(() => {
      if (++silent < 5) return;
      clearInterval(watch);
      hear = null;
      socket.readyState = 3;
      socket.onclose();
    }, 1000);
    hear = text => {
      silent = 0;
      if (text === 'welcome') { socket.readyState = 1; socket.onopen(); } else if (text !== 'beat') socket.onmessage({ data: text });
    };
    say(again ? 'hello again' : 'hello');
    if (isUp) say('up'); // the program may be another one than the first time
    return socket;
  }

  return {
    dial,
    tries: 2,
    // The new page is only a normal one, with the film behind it to be seen, if the program has let go before.
    leave: () => { say('bye'); setTimeout(() => location.reload(), 500); },
    // The program may only have been held up. Without this function it takes the page for one without our script.
    end: () => { say('bye'); delete window.__WT_HEAR__; },
    hasNoDesktop: false,
  };
})()
