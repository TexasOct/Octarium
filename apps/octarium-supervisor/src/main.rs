//! Local host management; independent of business wire and UI lifetimes.
//!
//! The caller supplies both the private directory and the business endpoint, so
//! the supervisor never reads host-specific paths back from disk.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut directory = None;
    let mut socket = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(flag) = arguments.next() {
        let value = arguments
            .next()
            .ok_or_else(|| format!("{flag:?}: expected a path"))?;
        match flag.to_str() {
            Some("--deployment") => directory = Some(std::path::PathBuf::from(value)),
            Some("--socket") => socket = Some(std::path::PathBuf::from(value)),
            _ => return Err(format!("unknown argument: {flag:?}").into()),
        }
    }
    let (directory, socket) = match (directory, socket) {
        (Some(directory), Some(socket)) => (directory, socket),
        _ => {
            return Err(
                "usage: octarium-supervisor --deployment <private-directory> --socket <endpoint>"
                    .into(),
            );
        }
    };
    octarium_daemon_manager::serve_local(&directory, &socket)?;
    Ok(())
}
