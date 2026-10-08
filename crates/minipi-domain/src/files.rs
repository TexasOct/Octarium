//! Neutral disk revision and newline values shared by services and client drafts.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FileFingerprint {
    pub size: u64,
    pub modified_nanos: Option<u128>,
    pub identity: Option<(u64, u64)>,
    pub content_digest: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LineEnding {
    None,
    Lf,
    CrLf,
    Cr,
    Mixed,
}
