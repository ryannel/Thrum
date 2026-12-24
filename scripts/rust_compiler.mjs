// The compiler `rust-toolchain.toml` names, for the page checks that run Cargo. `./dev compiler` moves it.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

export const CHANNEL = /^channel = "(.+)"$/m.exec(readFileSync(new URL('../rust-toolchain.toml', import.meta.url), 'utf8'))[1];

/** The compiler's own path. PATH may find another first, which builds everything again. */
export function rustc() {
  return execFileSync('rustup', ['which', '--toolchain', CHANNEL, 'rustc'], { encoding: 'utf8' }).trim();
}
