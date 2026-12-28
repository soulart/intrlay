#[derive(wire::Intrlay)]
struct Value { #[intrlay(project = "fields", project = "flatten")] values: Vec<u32> }
fn main() {}
