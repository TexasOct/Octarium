//! Best-effort process-start display metadata, never backend identity.
//! gethostname(3) may omit its NUL on truncation; never publish that prefix.
#[cfg(test)]
mod tests;

pub(super) fn hostname() -> Option<String> {
    let mut bytes = [0_u8; 256];
    // SAFETY: the buffer is writable for exactly the supplied byte length.
    let result = unsafe { libc::gethostname(bytes.as_mut_ptr().cast(), bytes.len()) };
    decode_hostname(result, &bytes)
}

fn decode_hostname(result: libc::c_int, bytes: &[u8]) -> Option<String> {
    if result != 0 {
        return None;
    }
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let name = std::str::from_utf8(&bytes[..end]).ok()?.to_owned();
    octarium_protocol::ServerIdentity::validate_hostname(&name).ok()?;
    Some(name)
}
