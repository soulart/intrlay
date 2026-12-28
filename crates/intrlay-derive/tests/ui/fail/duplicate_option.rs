#[derive(wire::Intrlay)]
#[intrlay(generate(setters = false, setters = true))]
struct Value(u32);
fn main() {}
