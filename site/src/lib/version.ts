import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const cargoToml = readFileSync(resolve(process.cwd(), '../Cargo.toml'), 'utf8');
const match = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);

if (!match) {
  throw new Error('Could not read package version from ../Cargo.toml');
}

export const CRATE_VERSION = match[1];
