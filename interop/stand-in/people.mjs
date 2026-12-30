// Several people with a stand-in for Stremio, each at a computer of their own, as the ones of ../native/proof.sh are.
import { linkSync, mkdirSync } from 'node:fs';
import { HERE, Ours } from '../native/proof/computers.mjs';

const { T } = process.env;

export class Person extends Ours {
  on_a_computer(command) {
    mkdirSync(this.dir + '/home');
    mkdirSync(this.dir + '/run', { mode: 0o700 });
    for (const file of ['stremiowt-rs', 'stremiowt-rs-call']) linkSync(`${T}/${file}`, `${this.dir}/${file}`);
    this.begin(HERE + '/../sandbox.sh', ['env', `XDG_RUNTIME_DIR=${this.dir}/run`, ...command], { T: this.dir, HOME: this.dir + '/home' });
  }
}
