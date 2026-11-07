//! Local host management; independent of business wire and UI lifetimes.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let directory = match (arguments.next(), arguments.next(), arguments.next()) {
        (Some(flag), Some(directory), None) if flag == "--deployment" => {
            std::path::PathBuf::from(directory)
        }
        _ => return Err("usage: octarium-supervisor --deployment <private-directory>".into()),
    };
    octarium_daemon_manager::serve_local(&directory)?;
    Ok(())
}
