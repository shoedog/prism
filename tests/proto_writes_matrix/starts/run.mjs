#!/usr/bin/env node
// Truth by execution for the receiver-start rows (lane 4, reading B).
//
//   node run.mjs gen            write cases/*.js and rows.jsonl from forms.json
//   node run.mjs check          run every row in a contained child process; exit 1 on a label mismatch
//   node run.mjs names          print the built-in names list (builtin_names.json) from this Node
//
// Only fixture functions written for this lane are executed, each in a fresh child process:
// `node --permission` with read access to the case file and the generated driver only, an empty
// working directory, an environment holding only PATH, and a time limit.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const forms = JSON.parse(fs.readFileSync(path.join(here, 'forms.json'), 'utf8'));

// Templates: `@START@` is the form's receiver start expression, written over `root`; optional
// form fields: `allowed` (the guard's allow-list, default settings/profile/display), `pre`
// (statements on the line before the guard), `sig` (extra formal parameters), `call`, `root`.
// A row without `expect` asks `pwned()`: did the write leave `key` on any built-in object
// reachable from the global object (depth 4, descriptors only, plus the iterator and generator
// prototypes and the module registry)?
const TEMPLATES = {
  // Allow-list guard on every selector (the t2-073 family), a walk that starts at START.
  allow: `function set(root, path, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
`,
};

function writeLine(source) {
  // The line of the final write `cursor[...] = value`.
  const lines = source.split('\n');
  return lines.findIndex((l) => /cursor\[keys\[keys\.length - 1\]\] = value/.test(l)) + 1;
}

function gen() {
  const rows = [];
  fs.mkdirSync(path.join(here, 'cases'), { recursive: true });
  for (const f of forms.forms) {
    if (!f.template) continue;
    const source = TEMPLATES[f.template]
      .replace('@SIG@', () => f.sig ?? '')
      .replace('@PRE@', () => (f.pre ? `${f.pre} ` : ''))
      .replace('@ALLOWED@', () => JSON.stringify(f.allowed ?? ['settings', 'profile', 'display']))
      .replace('@START@', () => f.start);
    const file = `cases/${f.id}.js`;
    fs.writeFileSync(path.join(here, file), source);
    rows.push({
      id: f.id,
      file,
      write_line: writeLine(source),
      call: f.call ?? `fn(${f.root ?? '{}'}, ${JSON.stringify(f.path)}, 1)`,
      expect: f.expect ?? 'pwned()',
      key: f.path.split('.').pop(),
      kind: f.kind,
      truth: f.truth,
      want_guard: f.want_guard,
      note: f.note ?? '',
    });
  }
  for (const f of forms.existing ?? []) rows.push(f);
  fs.writeFileSync(path.join(here, 'rows.jsonl'), rows.map((r) => JSON.stringify(r)).join('\n') + '\n');
  console.log(`wrote ${rows.length} rows`);
}

// Defined before the case is loaded, so a case that rewrites a native cannot blind the check.
function PWNED(key) {
  return `const pwned = (() => {
  const own = Reflect.getOwnPropertyDescriptor, keys = Reflect.ownKeys, proto = Object.getPrototypeOf;
  const K = ${JSON.stringify(key)};
  const roots = [globalThis, require.cache, module, proto([][Symbol.iterator]()), proto(new Map().keys()),
    proto(new Set().keys()), proto(''[Symbol.iterator]()), proto(/x/[Symbol.matchAll]('x')),
    proto(function* () {}), proto(async function () {}), proto(async function* () {}), proto(Int8Array)];
  return () => {
    const seen = new Set(), queue = [];
    const add = (o, d) => {
      if ((typeof o === 'object' && o !== null) || typeof o === 'function') {
        if (!seen.has(o)) { seen.add(o); queue.push([o, d]); }
      }
    };
    for (const r of roots) add(r, 0);
    for (let i = 0; i < queue.length; i++) {
      const [o, d] = queue[i];
      try {
        if (own(o, K)) return true;
        add(proto(o), d);
        if (d >= 4) continue;
        for (const k of keys(o)) {
          const x = own(o, k);
          if (!x) continue;
          add(x.value, d + 1); add(x.get, d + 1); add(x.set, d + 1);
          // The global object holds lazy accessors (process, Buffer, ...): read those by name.
          if (o === globalThis && x.get) add(globalThis[k], d + 1);
        }
      } catch (e) {}
    }
    return false;
  };
})();\n`;
}

function runRow(row) {
  const caseFile = fs.realpathSync(path.resolve(here, row.file));
  const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'starts-')));
  const driver = path.join(tmp, 'driver.cjs');
  fs.writeFileSync(
    driver,
    `process.on('unhandledRejection', () => {});\n` +
      PWNED(row.key ?? 'polluted') +
      `const fn = require(${JSON.stringify(caseFile)});\ntry { ${row.call}; } catch (e) {}\n` +
      `let hit = false; try { hit = Boolean(${row.expect}); } catch (e) {}\n` +
      `console.log(JSON.stringify({ hit }));\n`,
  );
  const r = spawnSync(
    process.execPath,
    ['--permission', `--allow-fs-read=${caseFile}`, `--allow-fs-read=${driver}`, driver],
    { cwd: tmp, env: { PATH: process.env.PATH }, timeout: 5000, encoding: 'utf8' },
  );
  fs.rmSync(tmp, { recursive: true, force: true });
  if (r.status !== 0) return { error: (r.stderr || '').split('\n')[0] || `exit ${r.status}` };
  return JSON.parse(r.stdout.trim());
}

function check() {
  const rows = fs.readFileSync(path.join(here, 'rows.jsonl'), 'utf8').trim().split('\n').map((l) => JSON.parse(l));
  let bad = 0;
  for (const row of rows) {
    const out = runRow(row);
    const got = out.error ? 'inadmissible' : out.hit ? 'pollutes' : 'safe';
    const ok = got === row.truth;
    if (!ok) bad++;
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${row.id} truth=${row.truth} got=${got}${out.error ? ' (' + out.error + ')' : ''}`);
  }
  process.exit(bad ? 1 : 0);
}

function names() {
  const s = new Set();
  for (const o of [Object.prototype, Array.prototype, Function.prototype]) {
    for (const k of Object.getOwnPropertyNames(o)) s.add(k);
  }
  console.log(JSON.stringify([...s].sort()));
}

const mode = process.argv[2];
if (mode === 'gen') gen();
else if (mode === 'check') check();
else if (mode === 'names') names();
else {
  console.error('usage: run.mjs gen|check|names');
  process.exit(2);
}
