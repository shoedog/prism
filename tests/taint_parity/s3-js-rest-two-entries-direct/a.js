import { exec } from 'child_process';
function finish(...ys) {
  exec(ys[1]); // @SINK
}
function entry() {
  const t = acquire(); // @SRC
  finish(t, "A");
  finish("B", t);
}
