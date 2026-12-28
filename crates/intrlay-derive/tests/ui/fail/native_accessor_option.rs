#[derive(wire::Intrlay)]
#[intrlay(rust(generate(getters = false)))]
struct Rust { value: u32 }

#[derive(wire::Intrlay)]
#[intrlay(cpp(generate(setters = false)))]
struct Cpp { value: u32 }

#[derive(wire::Intrlay)]
#[intrlay(csharp(generate(setters = false)))]
struct CSharp { value: u32 }

fn main() {}
