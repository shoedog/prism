import { exec } from 'child_process';
class Client {
  call(payload) {
    exec(payload); // @SINK
  }
}
function entry() {
  const t = acquire(); // @SRC
  const client = new Client();
  client.call(t);
}
