// node truth6.cjs DIR typescript.js [CAP]: every choice of a program is a decision; without a loop all of them are run (EXHAUSTIVE), else random.
const fs = require('fs'), path = require('path'); const [, , dir, tsp, cap] = process.argv, ts = require(tsp), CAP = +(cap || 60000);
const out = [], kinds = {};
for (const file of fs.readdirSync(dir).filter(f => /\.(js|ts|tsx)$/.test(f)).sort()) {
  // a logical assignment decides freely whether it stores; when it does not, its value has the truth it must have
  const src = fs.readFileSync(path.join(dir, file), 'utf8').replace(/(\w) (&&|\|\||\?\?)= (v\w\(\d+\))/g, (m, v, op, e) => `(B() ? (${v} = ${e}) : ${{ '&&': '0', '||': '1', '??': 'B()' }[op]})`).replace(/while \(true\)/g, 'while (tick())').replace(/async function f/, 'function* f').replace(/\bawait /g, 'yield '); // an `await` is run as a step of a generator
  const js = ts.transpileModule(src, { fileName: file.replace(/\.js$/, '.jsx'), compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None, allowJs: true, jsx: ts.JsxEmit.React, alwaysStrict: false } }).outputText;
  let trail = [], at = 0, steps = 0, last = {}, rnd = null; const pairs = new Set(), throws = /\btry \{/.test(src);
  const pick = n => { if (++steps > 400) throw new Error('STEP'); if (rnd) return Math.floor(rnd() * n); if (at === trail.length) trail.push([0, n]); return trail[at++][0]; };
  const B = () => pick(2) === 1, boom = () => { if (throws && pick(rnd ? 8 : 2) === 1) throw new Error('boom'); };
  const val = k => l => { const r = [1, 0, null][pick(3)]; boom(); last[k] = l; return r; }, read = k => l => { pairs.add(k + '\t' + last[k] + '\t' + l); boom(); return B(); };
  const o = { m() { boom(); return B() ? o : null; }, n() { return B(); } };
  const env = { B, c: () => { boom(); return B(); }, vx: val('x'), vy: val('y'), rx: read('x'), ry: read('y'), N: () => [null, 0, 1][pick(3)], O: () => B() ? o : null, Q: () => B() ? { a: 1 } : {}, W: () => B() ? [1] : [], K: () => 'a', foo: () => { boom(); return B(); },
    E: () => 7, M: () => B() ? 7 : 8, it: () => { const a = []; while (a.length < 2 && B()) a.push(1); return a; }, t: () => boom(), G: () => ({ get v() { boom(); return 1; } }), tick: () => { if (++steps > 400) throw new Error('STEP'); return true; } };
  for (const k of ['k', 'true', 'false', '0', '1', 'null', 'undefined']) Object.defineProperty(Number.prototype, k, { get() { return B(); }, configurable: true }); // `(x = vx(1))?.k` has a free truth value
  let make; try { make = new Function(...Object.keys(env), js + '\n;return f;')(...Object.values(env)); } catch (e) { kinds['not compiled'] = (kinds['not compiled'] || 0) + 1; out.push(file + '\tNOTCOMPILED'); continue; }
  const run = () => { at = steps = 0; last = { x: 0, y: 0 }; try { const g = make(1); if (g && g.next) for (let r = g.next(); !r.done; ) r = g.next(r.value); } catch (e) { if (!/boom|STEP|before initialization|null|undefined|not a function/.test(e.message)) throw e; } };
  let n = 0, done = false; const loop = /\b(while|for|do)\b/.test(src);
  if (!loop) for (; n < CAP; n++) { trail.length = at; run(); trail.length = at; while (trail.length && trail[trail.length - 1][0] + 1 === trail[trail.length - 1][1]) trail.pop(); if (!trail.length) { done = true; break; } trail[trail.length - 1][0]++; at = trail.length; }
  if (!done) { let s = 1; rnd = () => ((s = (Math.imul(s, 1103515245) + 12345) >>> 0) >>> 8 & 0xffff) / 65536; for (let i = 0; i < CAP / 3; i++) { s = Math.imul(i + 1, 2654435761) >>> 0; run(); } }
  const k = done ? 'EXHAUSTIVE' : 'RANDOM'; kinds[k] = (kinds[k] || 0) + 1; out.push(file + '\t' + k); for (const p of [...pairs].sort()) out.push(file + '\t' + p);
}
fs.writeFileSync(path.join(dir, 'TRUTH.tsv'), out.join('\n') + '\n'); console.log(process.version, kinds);
