//! Shared execution admission, independent of processes and registry storage.
//!
//! Claims survive handle drop and failed startup. There is intentionally no
//! release interface until exact physical cleanup can supply its proof.
//! RuntimeService's existing start/send paths are not yet wired to this module.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::domain::SessionId;
use crate::pi::history::SessionHeaderWire;
use minipi_api::identity::ResourceKey;
use minipi_api::{BackendError, ErrorCode, ServiceId, SessionKey, WorkspaceKey};

/// Captured service and workspace identity, validated before admission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReservationOwner {
    service: ServiceId,
    session: SessionKey,
}

impl ReservationOwner {
    pub fn new(service: ServiceId, session: SessionKey) -> Result<Self, BackendError> {
        service.validate_workspace(&session.workspace)?;
        if session.session.0.is_empty() {
            return Err(error(ErrorCode::InvalidInput, "empty session identity"));
        }
        Ok(Self { service, session })
    }

    pub fn service(&self) -> &ServiceId {
        &self.service
    }
    pub fn workspace(&self) -> &WorkspaceKey {
        &self.session.workspace
    }
    pub fn session(&self) -> &SessionId {
        &self.session.session
    }
}

/// Opaque authority-scoped identity; cloning/dropping cannot release ownership.
#[derive(Clone, Debug)]
pub struct ExecutionClaim {
    authority: Arc<Mutex<State>>,
    sequence: NonZeroU64,
}

impl ExecutionClaim {
    pub fn sequence(&self) -> NonZeroU64 {
        self.sequence
    }
}

#[derive(Clone, Debug)]
pub struct ExecutionReservations(Arc<Mutex<State>>);

#[derive(Debug)]
struct State {
    capacity: usize,
    next: u64,
    next_attempt: u64,
    claims: Vec<Record>,
}

#[derive(Debug)]
struct Record {
    sequence: NonZeroU64,
    owner: ReservationOwner,
    plan: Plan,
    saved: Option<PathBuf>,
    generation: Option<u64>,
    attempt: Option<NonZeroU64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Header {
    session: SessionId,
    cwd: PathBuf,
    version: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Plan {
    project_input: PathBuf,
    root_input: PathBuf,
    file_input: Option<PathBuf>,
    project: PathBuf,
    root: PathBuf,
    candidate: Option<PathBuf>,
    header: Option<Header>,
}

impl Default for ExecutionReservations {
    fn default() -> Self {
        Self::new(NonZeroUsize::new(128).expect("nonzero reservation capacity"))
    }
}

impl ExecutionReservations {
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self(Arc::new(Mutex::new(State {
            capacity: capacity.get(),
            next: 0,
            next_attempt: 0,
            claims: Vec::new(),
        })))
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, BackendError> {
        self.0
            .lock()
            .map_err(|_| error(ErrorCode::WorkerFailed, "reservation authority poisoned"))
    }

    /// Read-only preflight and atomic admission. Saved conflicts use path alone;
    /// every claim also retains canonical root plus original session identity.
    /// Relative captured roots/files resolve against the explicit project.
    pub fn admit(
        &self,
        owner: ReservationOwner,
        project: &Path,
        session_root: &Path,
        session_file: Option<&Path>,
    ) -> Result<ExecutionClaim, BackendError> {
        let mut state = self.lock()?;
        if state.claims.len() >= state.capacity {
            return Err(error(
                ErrorCode::Busy,
                "execution reservation capacity reached",
            ));
        }
        let next = state
            .next
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or_else(|| error(ErrorCode::Busy, "execution claim sequence exhausted"))?;
        let plan = Plan::read(&owner, project, session_root, session_file)?;
        for held in &state.claims {
            if plan.candidate.is_some() && held.saved == plan.candidate
                || held.plan.root == plan.root
                    && held.owner.session() == owner.session()
                    && (held.plan.file_input.is_none() || plan.file_input.is_none())
                || plan.candidate.is_some() && held.plan.root == plan.root && held.saved.is_none()
            {
                return Err(busy(held));
            }
        }
        state.next = next.get();
        state.claims.push(Record {
            sequence: next,
            owner,
            saved: plan.candidate.clone(),
            plan,
            generation: None,
            attempt: None,
        });
        Ok(ExecutionClaim {
            authority: Arc::clone(&self.0),
            sequence: next,
        })
    }

    fn index(
        &self,
        state: &State,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
    ) -> Result<usize, BackendError> {
        if !Arc::ptr_eq(&self.0, &claim.authority) {
            return Err(error(
                ErrorCode::StaleService,
                "claim belongs to another authority",
            ));
        }
        state
            .claims
            .iter()
            .position(|held| held.sequence == claim.sequence && &held.owner == owner)
            .ok_or_else(|| error(ErrorCode::StaleGeneration, "execution claim owner changed"))
    }

    /// Verify a captured owner and exact attached generation without applying
    /// new-admission barriers to a holder that already owns execution.
    pub fn verify(
        &self,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
        generation: Option<u64>,
    ) -> Result<(), BackendError> {
        let state = self.lock()?;
        let held = &state.claims[self.index(&state, claim, owner)?];
        if held.generation != generation {
            return Err(error(
                ErrorCode::StaleGeneration,
                "execution generation changed",
            ));
        }
        Ok(())
    }

    /// Revalidate and commit a checked attempt, then release the authority before
    /// the effect. Callback unwind becomes a retained failure without poisoning
    /// the authority. Finalization requires the same claim, owner, plan and attempt.
    pub fn with_start(
        &self,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
        effect: impl FnOnce(&Path, &Path, Option<&Path>) -> Result<u64, BackendError>,
    ) -> Result<u64, BackendError> {
        let (attempt, current) = {
            let mut state = self.lock()?;
            let index = self.index(&state, claim, owner)?;
            let held = &state.claims[index];
            if held.attempt.is_some() {
                return Err(error(
                    ErrorCode::Busy,
                    "execution startup already attempted",
                ));
            }
            let current = Plan::read(
                owner,
                &held.plan.project_input,
                &held.plan.root_input,
                held.plan.file_input.as_deref(),
            )?;
            if current != held.plan {
                return Err(error(
                    ErrorCode::ChangedDuringOperation,
                    "execution preflight changed",
                ));
            }
            let attempt = state
                .next_attempt
                .checked_add(1)
                .and_then(NonZeroU64::new)
                .ok_or_else(|| {
                    error(
                        ErrorCode::Busy,
                        "execution startup attempt sequence exhausted",
                    )
                })?;
            state.next_attempt = attempt.get();
            state.claims[index].attempt = Some(attempt);
            (attempt, current)
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            effect(
                &current.project,
                &current.root,
                current.candidate.as_deref(),
            )
        }))
        .unwrap_or_else(|_| Err(error(ErrorCode::WorkerFailed, "execution startup panicked")));
        let mut state = self.lock()?;
        let index = self.index(&state, claim, owner)?;
        let held = &mut state.claims[index];
        if held.attempt != Some(attempt) || held.plan != current || held.generation.is_some() {
            return Err(error(
                ErrorCode::StaleGeneration,
                "execution startup attempt changed",
            ));
        }
        let generation = outcome?;
        if generation == 0 {
            return Err(error(ErrorCode::InvalidInput, "zero runtime generation"));
        }
        held.generation = Some(generation);
        Ok(generation)
    }

    /// Bind a trusted correlated runtime path before its first mutation. The
    /// caller still must validate the get_state receipt and its startup lease.
    /// Promotion keeps root+ID ownership and removes only this broad root barrier.
    pub fn bind_saved(
        &self,
        claim: &ExecutionClaim,
        owner: &ReservationOwner,
        generation: u64,
        session_file: &Path,
    ) -> Result<PathBuf, BackendError> {
        let mut state = self.lock()?;
        let index = self.index(&state, claim, owner)?;
        let held = &state.claims[index];
        if held.generation != Some(generation) || generation == 0 {
            return Err(error(
                ErrorCode::StaleGeneration,
                "saved binding generation changed",
            ));
        }
        if canonical_future(&held.plan.root_input)? != held.plan.root
            || held.plan.project_input.canonicalize().map_err(read_error)? != held.plan.project
        {
            return Err(error(
                ErrorCode::ChangedDuringOperation,
                "binding ancestry changed",
            ));
        }
        let input = absolute(&held.plan.project, session_file);
        let path = canonical_future(&input)?;
        if held.saved.is_none() && path.parent() != Some(held.plan.root.as_path()) {
            return Err(error(
                ErrorCode::InvalidInput,
                "eventual saved path is outside the captured session root",
            ));
        }
        if let Some(bound) = &held.saved
            && bound != &path
        {
            return Err(error(
                ErrorCode::ChangedDuringOperation,
                "claim already bound to another saved path",
            ));
        }
        for (other_index, other) in state.claims.iter().enumerate() {
            if other_index != index && other.saved.as_ref() == Some(&path) {
                return Err(busy(other));
            }
        }
        match fs::symlink_metadata(&input) {
            Ok(_) => {
                let header = read_header(&input)?;
                validate_header(owner, &held.plan.project, &header)?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(read_error(error)),
        }
        // Revalidation refuses changed symlink ancestry before publication.
        if canonical_future(&input)? != path {
            return Err(error(
                ErrorCode::ChangedDuringOperation,
                "saved binding path changed",
            ));
        }
        state.claims[index].saved = Some(path.clone());
        Ok(path)
    }
}

impl Plan {
    fn read(
        owner: &ReservationOwner,
        project: &Path,
        root: &Path,
        file: Option<&Path>,
    ) -> Result<Self, BackendError> {
        if !project.is_absolute() {
            return Err(error(
                ErrorCode::InvalidInput,
                "project root must be explicit and absolute",
            ));
        }
        let canonical_project = project.canonicalize().map_err(read_error)?;
        if !canonical_project.is_dir() {
            return Err(error(
                ErrorCode::NotRegularFile,
                "project root is not a directory",
            ));
        }
        let root_input = absolute(&canonical_project, root);
        let canonical_root = canonical_future(&root_input)?;
        match fs::metadata(&root_input) {
            Ok(meta) if !meta.is_dir() => {
                return Err(error(
                    ErrorCode::NotRegularFile,
                    "session root is not a directory",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(read_error(error)),
        }
        let file_input = file.map(|file| absolute(&canonical_project, file));
        let (candidate, header) = if let Some(file) = &file_input {
            let path = canonical_future(file)?;
            let header = match fs::symlink_metadata(file) {
                Ok(_) => Some(read_header(file)?),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(read_error(error)),
            };
            if let Some(header) = &header {
                validate_header(owner, &canonical_project, header)?;
            }
            (Some(path), header)
        } else {
            let default = crate::pi::history::index::default_session_root(&canonical_project)
                .ok_or_else(|| error(ErrorCode::ReadFailed, "default session root unavailable"))?;
            let filter_cwd = canonical_future(&default)? != canonical_root;
            let entries = match fs::read_dir(&root_input) {
                Ok(entries) => Some(entries),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(read_error(error)),
            };
            let mut candidates = Vec::new();
            let mut seen = HashSet::new();
            for entry in entries.into_iter().flatten() {
                let file = entry.map_err(read_error)?.path();
                if file.extension().and_then(|extension| extension.to_str()) != Some("jsonl") {
                    continue;
                }
                let header = read_header(&file)?;
                if &header.session != owner.session() {
                    continue;
                }
                if header.cwd != canonical_project {
                    if filter_cwd {
                        continue;
                    }
                    return Err(error(
                        ErrorCode::InvalidInput,
                        "default-root candidate belongs to another project",
                    ));
                }
                let path = file.canonicalize().map_err(read_error)?;
                if seen.insert(path.clone()) {
                    candidates.push((path, header));
                }
            }
            if candidates.len() > 1 {
                return Err(error(
                    ErrorCode::Conflict,
                    "ambiguous existing session identity",
                ));
            }
            candidates
                .pop()
                .map_or((None, None), |(path, header)| (Some(path), Some(header)))
        };
        if canonical_future(&root_input)? != canonical_root
            || project.canonicalize().map_err(read_error)? != canonical_project
        {
            return Err(error(
                ErrorCode::ChangedDuringOperation,
                "preflight ancestry changed",
            ));
        }
        Ok(Self {
            project_input: project.to_path_buf(),
            root_input,
            file_input,
            project: canonical_project,
            root: canonical_root,
            candidate,
            header,
        })
    }
}

fn read_header(path: &Path) -> Result<Header, BackendError> {
    if !fs::metadata(path).map_err(read_error)?.is_file() {
        return Err(error(
            ErrorCode::NotRegularFile,
            "session candidate is not a regular file",
        ));
    }
    let mut line = String::new();
    BufReader::new(File::open(path).map_err(read_error)?)
        .read_line(&mut line)
        .map_err(read_error)?;
    let value: serde_json::Value = serde_json::from_str(&line).map_err(read_error)?;
    if !value.is_object() {
        return Err(error(
            ErrorCode::InvalidInput,
            "session header is not an object",
        ));
    }
    let header: SessionHeaderWire = serde_json::from_value(value).map_err(read_error)?;
    let id = header
        .id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| error(ErrorCode::InvalidInput, "missing session identity"))?;
    let cwd = header
        .cwd
        .map(PathBuf::from)
        .filter(|cwd| cwd.is_absolute())
        .ok_or_else(|| error(ErrorCode::InvalidInput, "missing absolute session cwd"))?;
    if header.record_type.as_deref() != Some("session") {
        return Err(error(
            ErrorCode::InvalidInput,
            "invalid session header type",
        ));
    }
    Ok(Header {
        session: SessionId::new(id),
        cwd: cwd.canonicalize().map_err(read_error)?,
        version: header.version,
    })
}

fn validate_header(
    owner: &ReservationOwner,
    project: &Path,
    header: &Header,
) -> Result<(), BackendError> {
    if &header.session != owner.session() || header.cwd != project {
        return Err(error(
            ErrorCode::InvalidInput,
            "saved header identity or project changed",
        ));
    }
    Ok(())
}

fn absolute(project: &Path, input: &Path) -> PathBuf {
    if input.is_absolute() {
        input.to_path_buf()
    } else {
        project.join(input)
    }
}

/// Resolve existing ancestry without creating directories or suppressing errors.
/// A dangling symlink is an error; only genuinely missing normal leaves extend
/// an existing canonical directory. Missing '..' ancestry is refused.
fn canonical_future(path: &Path) -> Result<PathBuf, BackendError> {
    if !path.is_absolute() {
        return Err(error(
            ErrorCode::InvalidInput,
            "canonical path must be absolute",
        ));
    }
    let mut cursor = path;
    let mut leaves = Vec::new();
    loop {
        match fs::symlink_metadata(cursor) {
            Ok(_) => {
                let mut canonical = cursor.canonicalize().map_err(read_error)?;
                if !leaves.is_empty() && !canonical.is_dir() {
                    return Err(error(
                        ErrorCode::NotRegularFile,
                        "missing leaf ancestry is not a directory",
                    ));
                }
                for leaf in leaves.into_iter().rev() {
                    canonical.push(leaf);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let leaf = cursor.file_name().ok_or_else(|| {
                    crate::app::execution_reservations::error(
                        ErrorCode::InvalidInput,
                        "missing path has unsafe ancestry",
                    )
                })?;
                leaves.push(leaf.to_os_string());
                cursor = cursor.parent().ok_or_else(|| {
                    crate::app::execution_reservations::error(
                        ErrorCode::InvalidInput,
                        "missing path has no existing ancestor",
                    )
                })?;
            }
            Err(error) => return Err(read_error(error)),
        }
    }
}

fn error(code: ErrorCode, detail: impl Into<String>) -> BackendError {
    BackendError::new(code, detail)
}
fn read_error(error: impl std::fmt::Display) -> BackendError {
    BackendError::new(ErrorCode::ReadFailed, error.to_string())
}
fn busy(held: &Record) -> BackendError {
    let mut error = error(
        ErrorCode::Busy,
        format!(
            "execution owned by workspace {} service {} claim {}",
            held.owner.workspace().workspace,
            held.owner.service().epoch,
            held.sequence
        ),
    );
    error.resource = Some(Box::new(ResourceKey::Workspace(
        held.owner.workspace().clone(),
    )));
    error
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod startup_tests;
