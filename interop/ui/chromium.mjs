// Chromium without a window, for WebView2. The page is at the address it has in Stremio 5, and our script comes the way `devtools.rs` sends it.
import { spawn } from 'node:child_process';
import { connected, PROFILE } from '../stand-in/devtools.mjs';
import { beforeWindows, ON_WINDOWS, TLS_PORT } from './site.mjs';

export async function start(width, height) {
  const browser = spawn(process.env.WT_BROWSER, ['--headless', '--no-sandbox', '--disable-gpu', '--no-first-run', '--mute-audio', '--ignore-certificate-errors',
    `--user-data-dir=${PROFILE}`, '--remote-debugging-port=0', `--host-resolver-rules=MAP web.stremio.com:443 127.0.0.1:${TLS_PORT}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, 'about:blank'], { stdio: 'ignore' });
  const call = await connected(() => {});
  await call('Page.enable');
  await call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await call('Page.addScriptToEvaluateOnNewDocument', { source: beforeWindows });
  const mouse = (type, x, y, buttons, more) => call('Input.dispatchMouseEvent', { type, x, y, buttons, ...more });
  return {
    address: ON_WINDOWS,
    open: url => call('Page.navigate', { url }),
    async ask(expression) {
      const { result, exceptionDetails } = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: false });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
      return result.value;
    },
    async drag([x, y], ...to) {
      await mouse('mouseMoved', x, y, 0);
      await mouse('mousePressed', x, y, 1, { button: 'left', clickCount: 1 });
      for ([x, y] of to) await mouse('mouseMoved', x, y, 1, { button: 'left' });
      await mouse('mouseReleased', x, y, 0, { button: 'left', clickCount: 1 });
    },
    move: (x, y) => mouse('mouseMoved', x, y, 0),
    async key(text) {
      const code = { key: text, code: 'Key' + text.toUpperCase(), windowsVirtualKeyCode: text.toUpperCase().charCodeAt(0) };
      await call('Input.dispatchKeyEvent', { type: 'keyDown', text, ...code });
      await call('Input.dispatchKeyEvent', { type: 'keyUp', ...code });
    },
    picture: async () => Buffer.from((await call('Page.captureScreenshot', { format: 'png' })).data, 'base64'),
    end: () => browser.kill('SIGKILL'),
  };
}
