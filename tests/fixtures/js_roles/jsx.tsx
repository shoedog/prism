export function j1(c: any) {
  let X = c;
  log();
  sink(<X X={X} />);
  return 0;
}
export function j2(c: any) {
  let X = c;
  log();
  sink(<div X="1" />);
  return 0;
}
export function j3(React: any, c: any) {
  React = c;
  log();
  return (React = <div React />);
}
