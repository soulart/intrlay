#[path = "../../../../target/library-adapters/bindings.rs"]
mod bindings;

use intrlay::Intrlay;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("target/library-adapters/sample.bin")?;
    let sample = bindings::Sample::decode(&bytes, 0)?;
    assert_eq!(sample.bounds.min.y, -2.0);
    assert_eq!(sample.bounds.max.z, 6.0);
    assert_eq!(sample.points[1].x, 10.0);
    assert_eq!(sample.matrix.y_axis.z, 6.0);
    assert!(sample.mask.x && !sample.mask.y && sample.mask.z);
    assert_eq!(sample.labels, ["one", "two 🦀"]);
    assert_eq!(
        intrlay::create::<bindings::Sample>(&sample)?.as_ref(),
        bytes
    );

    let bytes = std::fs::read("target/library-adapters/connection.bin")?;
    let connection = bindings::Connection::decode(&bytes, 0)?;
    let bindings::SocketAddr::V6 { address } = &connection.peer else {
        return Err("expected an IPv6 socket address".into());
    };
    assert_eq!(address.ip, std::net::Ipv6Addr::LOCALHOST.octets());
    assert_eq!(
        (address.port, address.flowinfo, address.scope_id),
        (443, 7, 2)
    );
    assert_eq!(connection.timeout_ms, 1234);
    assert_eq!(connection.ids, [1, u32::MAX]);
    assert_eq!(
        intrlay::create::<bindings::Connection>(&connection)?.as_ref(),
        bytes
    );
    Ok(())
}
