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
// (statements on the line before the guard), `mid` (statements after the walk's start is
// chosen), `post` (statements before the final write), `top` (module-level statements before
// the function), `sig` (extra formal parameters), `call`, `root`.
// Templates: `allow` walks a dotted path in a loop; `fill` is `allow` whose walk fills a missing
// slot as it descends; `nonloop` selects one allow-listed key with no loop, so the start is read
// on its own, not through the loop's descent; `allow_ts` is `allow` in TypeScript with the
// walk's root as a last, optionally defaulted formal; `nonloop_ts` is `nonloop` in TypeScript
// (`bottom`: statements after the function); `exact` guards the whole path against two exact
// strings and walks the names of the path it was split into (`exact`: the two strings, `delim`:
// the split argument as source text).
// A form field `others` maps a line of the case to the grade of every other fact of the file
// (a store in the walk, for instance): the test fails on a fact the row does not list.
// A row without `expect` asks `pwned()`: did the write leave `key` on any built-in object
// reachable from the global object (depth 4, descriptors only, plus the iterator and generator
// prototypes and the module registry)?
const TEMPLATES = {
  // Allow-list guard on every selector (the t2-073 family), a walk that starts at START.
  allow: {
    ext: 'js',
    source: `@TOP@function set(root, path, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  @MID@for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    @STEP@cursor = cursor[key];
    if (cursor == null) return root;
  }
  @POST@cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
`,
  },
  // `allow` whose walk fills a missing slot as it descends (the creating walk of a set-by-path).
  fill: {
    ext: 'js',
    source: `@TOP@function set(root, path, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = @STEP@;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
`,
  },
  // One allow-listed selector, no loop: START is the fallback of the selection.
  nonloop: {
    ext: 'js',
    nonloop: true,
    source: `@TOP@function set(root, key, prop, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  if (!allowed.has(key)) return root;
  const target = root[key] || @START@;
  @POST@target[prop] = value;
  return root;
}

module.exports = set;
`,
  },
  nonloop_ts: {
    ext: 'ts',
    nonloop: true,
    typescript: true,
    source: `@TOP@function set(root: any, key: string, prop: string, value: any@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  if (!allowed.has(key)) return root;
  const target = root[key] || @START@;
  @POST@target[prop] = value;
  return root;
}
@BOTTOM@
module.exports = set;
`,
  },
  // A guarded selection followed by a second read of the same spelling under another binding.
  shadow: {
    ext: 'js',
    source: `@TOP@function set(root, key, name, prop, value@SIG@) {
  const allowed = new Set(["settings"]);
  if (!allowed.has(key)) return root;
  let target = root[key];
  @MID@target[prop] = value;
  return root;
}

module.exports = set;
`,
  },
  // `allow` as an ES module function (the module's default export) and as a class method.
  esm: {
    ext: 'mjs',
    source: `@TOP@export default function set(root, path, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  @MID@for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    @STEP@cursor = cursor[key];
    if (cursor == null) return root;
  }
  @POST@cursor[keys[keys.length - 1]] = value;
  return root;
}
`,
  },
  method: {
    ext: 'js',
    source: `@TOP@class S {
 set(root, path, value@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  @MID@for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    @STEP@cursor = cursor[key];
    if (cursor == null) return root;
  }
  @POST@cursor[keys[keys.length - 1]] = value;
  return root;
 }
}

module.exports = S;
`,
  },
  // `allow` as an arrow function owner `set` inside an outer function `g(o, path, value)` that
  // passes its own `o` as the root: the arrow can read `o` as a captured name and the outer
  // function's `arguments` (an arrow has none of its own). The arrow is the owner graded.
  outer_arrow: {
    ext: 'js',
    source: `@TOP@function g(o, path, value@SIG@) {
  const set = (root, path, value) => {
    @PRE@const allowed = new Set(@ALLOWED@);
    const keys = path.split(".");
    let cursor = @START@;
    @MID@for (const key of keys.slice(0, -1)) {
      if (!allowed.has(key)) return root;
      @STEP@cursor = cursor[key];
      if (cursor == null) return root;
    }
    @POST@cursor[keys[keys.length - 1]] = value;
    return root;
  };
  return set(o, path, value);
}

module.exports = g;
`,
  },
  // An exact-path allow-list: the path is one of two strings, split into the names it walks.
  exact: {
    ext: 'js',
    exact: true,
    source: `@TOP@function put(root, path, field, value) {
  if (path !== @A@ && path !== @B@) {
    return root;
  }
  let cursor = root;
  for (const key of path.split(@DELIM@)) {
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[field] = value;
  return root;
}

module.exports = put;
`,
  },
  allow_ts: {
    ext: 'ts',
    typescript: true,
    source: `@TOP@function set(path: string, value: any, root@Q@: any@SIG@) {
  @PRE@const allowed = new Set(@ALLOWED@);
  const keys = path.split(".");
  let cursor = @START@;
  @MID@for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  @POST@cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
`,
  },
};

function writeLine(source) {
  // The line of the final write `cursor[...] = value`.
  const lines = source.split('\n');
  return (
    lines.findIndex((l) => /(cursor\[keys\[keys\.length - 1\]\]|target\[prop\]|cursor\[field\]) = value/.test(l)) + 1
  );
}

function gen() {
  const rows = [];
  fs.mkdirSync(path.join(here, 'cases'), { recursive: true });
  for (const f of forms.forms) {
    if (!f.template) continue;
    const template = TEMPLATES[f.template];
    const source = template.source
      .replace('@TOP@', () => (f.top ? `${f.top}\n` : ''))
      .replace('@Q@', () => (f.optional ? '?' : ''))
      .replace('@SIG@', () => f.sig ?? '')
      .replace('@PRE@', () => (f.pre ? `${f.pre} ` : ''))
      .replace('@MID@', () => (f.mid ? `${f.mid}\n  ` : ''))
      .replace('@POST@', () => (f.post ? `${f.post}\n  ` : ''))
      .replace('@BOTTOM@', () => (f.bottom ? `${f.bottom}\n` : ''))
      .replace('@A@', () => JSON.stringify(f.exact?.[0]))
      .replace('@B@', () => JSON.stringify(f.exact?.[1]))
      .replace('@DELIM@', () => f.delim ?? '"."')
      .replace('@STEP@', () =>
        f.template === 'fill' ? (f.step ?? 'cursor[key]') : f.step ? `${f.step}\n    ` : '',
      )
      .replace('@ALLOWED@', () => JSON.stringify(f.allowed ?? ['settings', 'profile', 'display']))
      .replace('@START@', () => f.start);
    const ext = f.ext ?? template.ext;
    const file = `cases/${f.id}.${ext}`;
    fs.writeFileSync(path.join(here, file), source);
    // A .tsx case is graded as TSX but run as its .ts twin (Node strips types of .ts only).
    let truthFile;
    if (ext === 'tsx') {
      truthFile = `cases/${f.id}.tsx.ts`;
      fs.writeFileSync(path.join(here, truthFile), source);
    }
    const prop = f.path.split('.').pop();
    const defaultCall = template.nonloop
      ? `fn(${f.root ?? '{}'}, ${JSON.stringify(f.key ?? (f.allowed ?? ['settings', 'profile', 'display'])[0])}, ${JSON.stringify(prop)}, 1)`
      : template.typescript
        ? `fn(${JSON.stringify(f.path)}, 1${f.root ? `, ${f.root}` : ''})`
        : `fn(${f.root ?? '{}'}, ${JSON.stringify(f.path)}, 1)`;
    rows.push({
      id: f.id,
      file,
      ...(truthFile ? { truth_file: truthFile } : {}),
      write_line: writeLine(source),
      call: f.call ?? defaultCall,
      expect: f.expect ?? 'pwned()',
      key: prop,
      kind: f.kind,
      truth: f.truth,
      want_guard: f.want_guard,
      note: f.note ?? '',
      ...(f.others ? { others: f.others } : {}),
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
  const caseFile = fs.realpathSync(path.resolve(here, row.truth_file ?? row.file));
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
  // The prototypes a value of a plain-data graph (or of JSON.parse) can read members from,
  // and the symbol and bigint ones for safety.
  for (const o of [
    Object.prototype,
    Array.prototype,
    Function.prototype,
    String.prototype,
    Number.prototype,
    Boolean.prototype,
    BigInt.prototype,
    Symbol.prototype,
  ]) {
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
