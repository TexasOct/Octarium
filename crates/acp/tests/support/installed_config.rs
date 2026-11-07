//! Configuration only for explicit ignored installed-provider controls.
pub fn codex_config() -> octarium_acp::protocol::AcpAgentConfig {
    octarium_acp::protocol::AcpAgentConfig::new(
        std::env::var_os("OCTARIUM_CODEX_ACP_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "codex-acp".into()),
    )
}
