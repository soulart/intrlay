#[derive(wire::Intrlay)]
struct Value { #[intrlay(generate(create = false))] value: u32 }
fn main() {}
