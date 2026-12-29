// A computer of ../proof.sh with the original's program: crates/wt-interop/src/bin/original.rs, whose lines pass through here, and
// the network to the others. Arguments: that program, the file of the network, and the program's own arguments.
import { spawn } from 'node:child_process';
import readline from 'node:readline';
import { reach, serve } from './net.mjs';

const [program, file, kind, name, room, ...rest] = process.argv.slice(2);
const person = spawn(program, [kind, name, room, kind === 'guest' ? await reach(file) : 0, ...rest], { stdio: ['inherit', 'pipe', 'inherit'] });
readline.createInterface({ input: person.stdout }).on('line', async line => {
  const { relay } = JSON.parse(line);
  if (relay && kind === 'host') await serve(relay, file);
  console.log(line);
});
person.on('close', code => process.exit(code ?? 1));
