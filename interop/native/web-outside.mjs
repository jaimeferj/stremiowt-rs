// Outside the sandbox: a file socket that leads to web.stremio.com and nowhere else.
import net from 'node:net'; import { rmSync } from 'node:fs';
const path = process.env.T + '/web.sock'; rmSync(path, { force: true });
net.createServer(a => { const b = net.connect(443, 'web.stremio.com'); a.pipe(b).pipe(a); a.on('error', () => b.destroy()); b.on('error', () => a.destroy()); }).listen(path);
