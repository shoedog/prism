fn use_(_x: i32) {}
fn s187(v: &mut Vec<i32>, i: usize, o: i32) {
    *v.get_mut(i).unwrap() = o;
    use_(i as i32);
    use_(o);
}
fn s188(o: i32) -> i32 {
    let n = o + 0;
    let (a, b) = (o, 2);
    let m: i32 = o;
    use_(a);
    use_(b);
    use_(m);
    n
}
