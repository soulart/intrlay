#[derive(wire::Intrlay)]
#[intrlay(javascript(generate(getters = false)))]
struct Value(u32);
fn main() {}
