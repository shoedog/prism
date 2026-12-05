import { exec } from 'child_process';
function pick(v) {
  return v;
}
function entry() {
  const o = {};
  o.first = acquire(); // @SRC
  const a = pick(o.first);
  const b = pick(o.second);
  exec(b); // @SINK
}
