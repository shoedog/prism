import { exec } from 'child_process';
function sh(...p) {
  exec(p.join(' ')); // @SINK
}
function entry() {
  const t = acquire(); // @SRC
  sh(t);
}
