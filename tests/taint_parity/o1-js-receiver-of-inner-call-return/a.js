import { exec } from 'child_process';
function sink(s) {
  exec(s); // @SINK
}
function wrap(v) {
  return v.trim();
}
function entry() {
  const t = acquire(); // @SRC
  const r = wrap(t);
  sink(r);
}
