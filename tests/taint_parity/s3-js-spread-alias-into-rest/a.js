import { exec } from 'child_process';
function pack(a, ...rest) {
  exec(rest.join(' ')); // @SINK
}
function entry(t) { // @SRC
  const xs = [t, 'x'];
  pack('p', ...xs);
}
