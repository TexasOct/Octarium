//! A bounded source-order page, never a complete-history or execution claim.
use octarium_api::SessionHistoryPage;
use octarium_domain::session::history::HistoryPageContinuity;
use serde::{Deserialize, Serialize};

use super::{BorrowedSessionEntries, WireSessionEntry};
use crate::{
    error::WireBackendError,
    ids::{BorrowedServiceId, BorrowedSessionKey, WireServiceId, WireSessionKey},
};

/// Advertises support for opt-in history reads that never fall back to EOF.
pub const FEATURE_HISTORY_PAGE_STRICT_ANCHOR: &str = "session.history_page.strict_anchor.v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSessionHistoryPage {
    pub session: WireSessionKey,
    pub service: WireServiceId,
    pub incarnation: u64,
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuity: Option<HistoryPageContinuity>,
    pub entries: Vec<WireSessionEntry>,
    pub next_older: Option<String>,
    pub source_bytes: u64,
    pub scanned_bytes: u64,
}
impl From<&SessionHistoryPage> for WireSessionHistoryPage {
    fn from(value: &SessionHistoryPage) -> Self {
        Self {
            session: (&value.session).into(),
            service: (&value.service).into(),
            incarnation: value.incarnation,
            view: value.view.clone(),
            continuity: value.continuity.clone(),
            entries: value.entries.iter().map(Into::into).collect(),
            next_older: value.next_older.clone(),
            source_bytes: value.source_bytes,
            scanned_bytes: value.scanned_bytes,
        }
    }
}
impl TryFrom<WireSessionHistoryPage> for SessionHistoryPage {
    type Error = WireBackendError;
    fn try_from(value: WireSessionHistoryPage) -> Result<Self, Self::Error> {
        let session = value.session.to_api()?;
        let service = value.service.to_api()?;
        service
            .validate_workspace(&session.workspace)
            .map_err(|_| {
                WireBackendError::invalid("history page service does not own its workspace")
            })?;
        if value.view.len() > 128
            || value
                .next_older
                .as_ref()
                .is_some_and(|token| token.len() > 128)
            || value.entries.len() > 512
            || value
                .continuity
                .as_ref()
                .is_some_and(|continuity| !continuity.is_valid_for(value.entries.len()))
        {
            return Err(WireBackendError::invalid("history page exceeds its limits"));
        }
        Ok(Self {
            session,
            service,
            incarnation: value.incarnation,
            view: value.view,
            continuity: value.continuity,
            entries: value.entries.into_iter().map(Into::into).collect(),
            next_older: value.next_older,
            source_bytes: value.source_bytes,
            scanned_bytes: value.scanned_bytes,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct BorrowedSessionHistoryPage<'a> {
    session: BorrowedSessionKey<'a>,
    service: BorrowedServiceId<'a>,
    incarnation: u64,
    view: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    continuity: Option<&'a HistoryPageContinuity>,
    entries: BorrowedSessionEntries<'a>,
    next_older: Option<&'a str>,
    source_bytes: u64,
    scanned_bytes: u64,
}

impl<'a> From<&'a SessionHistoryPage> for BorrowedSessionHistoryPage<'a> {
    fn from(value: &'a SessionHistoryPage) -> Self {
        Self {
            session: (&value.session).into(),
            service: (&value.service).into(),
            incarnation: value.incarnation,
            view: value.view.as_str(),
            continuity: value.continuity.as_ref(),
            entries: BorrowedSessionEntries(&value.entries),
            next_older: value.next_older.as_deref(),
            source_bytes: value.source_bytes,
            scanned_bytes: value.scanned_bytes,
        }
    }
}

#[cfg(test)]
mod tests;
