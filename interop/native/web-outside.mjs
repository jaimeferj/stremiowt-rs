// Outside the sandbox: a file socket that leads to web.stremio.com and nowhere else.
// The address alone is not enough: it is Cloudflare's, which would lead to any of its sites, so the name in the TLS greeting has to match.
import net from 'node:net'; import { existsSync, rmSync } from 'node:fs';
// While there is this file, the network is away.
const off = process.env.T + '/web.off';
const path = process.env.T + '/web.sock', name = Buffer.from('\0\0\x0fweb.stremio.com', 'latin1'); rmSync(path, { force: true });
net.createServer(a => { a.on('error', () => {}); a.once('data', hello => { if (existsSync(off) || !hello.includes(name)) return a.destroy();
  const b = net.connect(443, 'web.stremio.com'); b.write(hello); a.pipe(b).pipe(a); a.on('error', () => b.destroy()); b.on('error', () => a.destroy()); }); }).listen(path);
