import { exec } from 'child_process';
function run(...xs) {
  observe(xs.length); // @SINK
}
function entry() {
  const t = acquire(); // @SRC
  observe(run(...['fixed', t]));
}
