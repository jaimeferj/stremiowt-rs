// As much of a Chromium with a debugging port as `devtools.rs` uses, around the page of `page.mjs`.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';

export class Browser {
  #context = 0;
  #page = null;
  #socket = null;
  /** What waits until the program has let go. */
  #parted = null;
  /** A list here holds up what the browser is told. */
  held = null;
  /** What a page is answered with. Without any, the browser shows a page of its own. */
  status = 200;
  /** What it does when it is asked for the page again: 'refuse', or 'wait' for `come`. */
  mood = null;
  /** How often it was. */
  asked = 0;

  constructor(run) { this.run = run; this.#forget(); }

  /** Whatever a debugger has asked for ends with its connection. The functions it has put into the page stay, and do nothing. */
  #forget() { Object.assign(this, { attached: false, leaving: false, names: new Set(), scripts: [], hasContexts: false }); }

  /** A new document. True if a script came into it. */
  load(page) {
    this.#page = page;
    const responseStatus = this.status;
    page.performance = { ...page.performance, timeOrigin: 1.5e12 + this.#context, getEntriesByType: () => [{ responseStatus }] };
    if (!responseStatus) page.location.origin = 'null';
    this.#context += 7;
    if (this.hasContexts) this.#tell('Runtime.executionContextsCleared', {});
    for (const name of this.names) this.#bind(name);
    if (this.hasContexts) this.#tell('Runtime.executionContextCreated', { context: { id: this.#context } });
    this.scripts.forEach(script => this.run(script));
    return this.scripts.length > 0;
  }

  #bind(name) {
    const context = this.#context;
    this.#page[name] = payload => { if (this.names.has(name)) this.#tell('Runtime.bindingCalled', { name, payload, executionContextId: context }); };
  }

  /** Says where it is as Chromium does. The other file is there for as long as the browser, which ends if somebody removes it. */
  async listen(profile) {
    fs.mkdirSync(profile, { recursive: true });
    const lock = profile + '/lockfile', path = '/devtools/browser/' + process.pid;
    fs.writeFileSync(lock, '');
    setInterval(() => fs.existsSync(lock) || process.exit(), 20);
    const server = http.createServer((_, response) => response.writeHead(404).end());
    server.on('upgrade', (request, socket) => {
      if (request.url !== path) return socket.destroy();
      const key = createHash('sha1').update(request.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
      socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
      this.#serve(socket);
    });
    await new Promise(done => server.listen(0, '127.0.0.1', done));
    fs.writeFileSync(profile + '/DevToolsActivePort', server.address().port + '\n' + path);
  }

  #serve(socket) {
    let data = Buffer.alloc(0);
    socket.on('data', chunk => {
      data = Buffer.concat([data, chunk]);
      for (;;) {
        if (data.length < 14) return; // even the shortest order is longer
        const short = data[1] & 127, at = short < 126 ? 2 : short === 126 ? 4 : 10;
        const length = short < 126 ? short : short === 126 ? data.readUInt16BE(2) : Number(data.readBigUInt64BE(2));
        if (data.length < at + 4 + length) return;
        const mask = data.subarray(at, at + 4), text = data.subarray(at + 4, at + 4 + length).map((byte, i) => byte ^ mask[i % 4]);
        const order = () => this.#order(socket, JSON.parse(Buffer.from(text).toString()));
        if (this.held) this.held.push(order);
        else if ((data[0] & 15) === 1) order();
        data = data.subarray(at + 4 + length);
      }
    });
    socket.on('error', () => {});
    socket.on('end', () => socket.destroy());
    socket.on('close', () => { if (socket === this.#socket) { this.#socket = null; this.#forget(); this.#parted?.(); this.#parted = null; } });
  }

  /** The page that leaves gives the program half a second to let go. Here it takes as long as it takes: the computer may be busy. */
  whenFree(then) { if (this.leaving) this.#parted = then; else then(); }

  drop() { this.#socket.destroy(); }
  come() { this.#page.location.reload(); }
  release() { const orders = this.held; this.held = null; orders.forEach(order => order()); }

  #send(socket, message) {
    const text = Buffer.from(JSON.stringify(message)), head = Buffer.alloc(10);
    head[0] = 0x81; head[1] = 127; head.writeBigUInt64BE(BigInt(text.length), 2);
    if (!socket.destroyed) socket.write(Buffer.concat([head, text]));
  }
  #tell(method, params) { this.#send(this.#socket, { method, params, sessionId: 'S' }); }

  #order(socket, { id, method, params, sessionId }) {
    const answer = result => this.#send(socket, { id, result, sessionId });
    const refuse = message => this.#send(socket, { id, error: { code: -32000, message }, sessionId });
    if (!method.startsWith('Target.') && !(sessionId === 'S' && this.attached)) return refuse('Session with given id not found.');
    switch (method) {
      case 'Target.setDiscoverTargets':
        this.#socket = socket;
        for (const [targetId, type] of [['W', 'service_worker'], ['P', 'page']]) this.#send(socket, { method: 'Target.targetCreated', params: { targetInfo: { targetId, type } } });
        return answer({});
      case 'Target.attachToTarget':
        if (params.targetId !== 'P') return refuse('No target with given id found');
        this.attached = true;
        return answer({ sessionId: 'S' });
      case 'Runtime.enable':
        this.hasContexts = true;
        this.#tell('Runtime.executionContextCreated', { context: { id: this.#context } });
        return answer({});
      case 'Runtime.addBinding': this.names.add(params.name); this.#bind(params.name); return answer({});
      case 'Page.addScriptToEvaluateOnNewDocument': this.scripts.push(params.source); return answer({ identifier: '1' });
      case 'Runtime.evaluate': {
        if (params.contextId && params.contextId !== this.#context) return refuse('Cannot find context with specified id');
        this.leaving ||= params.expression.endsWith('("leave")');
        try { return answer({ result: params.returnByValue ? { value: this.run(params.expression) } : (this.run(params.expression), {}) }); }
        catch (e) { return answer({ result: {}, exceptionDetails: { text: String(e) } }); }
      }
      case 'Page.reload':
        this.asked++;
        if (this.mood === 'refuse') return refuse('Not now');
        if (this.mood !== 'wait') this.come();
        return answer({});
      case 'Page.enable': case 'Emulation.setDefaultBackgroundColorOverride': return answer({});
      default: return refuse(`'${method}' wasn't found`);
    }
  }
}
