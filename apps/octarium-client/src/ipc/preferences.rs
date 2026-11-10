//! Shared detached client bootstrap. Call only on a worker: connect, import,
//! registry validation and file identity resolution can block.

#![allow(
    dead_code,
    reason = "preference helpers kept for the restored client shell"
)]
use std::path::Path;

use octarium_api::BackendId;
use octarium_store::persistence::{ClientPreferenceStore, ClientStateV4};

use super::ClientControl;

pub(crate) fn client_directory() -> std::path::PathBuf {
    octarium_paths::UserPaths::discover().client().to_path_buf()
}

pub(crate) fn open_remote_preferences(
    control: &ClientControl,
    directory: &Path,
    backend_id: BackendId,
) -> Result<ClientPreferenceStore, String> {
    let document_path = directory.join("client-state-v4.json");
    let seed = if document_path.try_exists().map_err(|e| e.to_string())? {
        None
    } else {
        let artifact: octarium_wire::WireClientImport = control
            .client()
            .call(
                octarium_wire::OPERATION_CLIENT_IMPORT,
                serde_json::json!({"schema": octarium_wire::WIRE_SCHEMA_VERSION}),
            )
            .map_err(|e| e.to_string())?;
        Some(validate_import(artifact, &backend_id)?)
    };
    let registry_control = control.clone();
    let authority_control = control.clone();
    let file_control = control.clone();
    let file_backend = backend_id.clone();
    let store = ClientPreferenceStore::remote(document_path, backend_id.clone(), seed, move || {
        registry_control
            .registry()
            .map_err(|e| e.to_string())?
            .to_api()
            .map_err(|e| e.to_string())
    })
    .map_err(|e| e.to_string())?
    .with_removal_authority(move || {
        authority_control
            .registry_authority()
            .map_err(|e| e.to_string())
    })
    .with_file_identity(move |workspace, file| {
        let key = octarium_api::WorkspaceKey {
            backend: file_backend.clone(),
            workspace: workspace.clone(),
        };
        let observation = file_control
            .open_workspace_key(key)
            .map_err(|e| e.to_string())?;
        let outcome = observation
            .files()
            .execute(octarium_wire::WireFileOperation::Resolve {
                path: octarium_wire::WirePath::from_path(file.as_path())
                    .map_err(|e| e.to_string())?,
            })
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("daemon file identity: {e:?}"))?;
        let octarium_wire::WireFileValue::Resolved { path } = outcome else {
            return Err("unexpected daemon file identity response".into());
        };
        let path = path.to_path_buf();
        if path.is_absolute() {
            octarium_domain::workspace::WorkspaceFileId::from_absolute_path(path)
        } else {
            octarium_domain::workspace::WorkspaceFileId::new(path)
        }
        .map_err(|e| e.to_string())
    });
    Ok(store)
}

fn validate_import(
    artifact: octarium_wire::WireClientImport,
    backend: &BackendId,
) -> Result<ClientStateV4, String> {
    if !octarium_wire::schema_is_supported(artifact.schema)
        || artifact.backend.to_api().map_err(|e| e.to_string())? != *backend
        || artifact.format != octarium_wire::CLIENT_IMPORT_FORMAT
        || artifact.bytes.len() > octarium_wire::MAX_CLIENT_IMPORT_BYTES
    {
        return Err("Daemon returned an incompatible client migration artifact".into());
    }
    serde_json::from_slice::<ClientStateV4>(&artifact.bytes).map_err(|e| {
        format!("Invalid client migration artifact; existing data was not replaced: {e}")
    })
}

#[cfg(test)]
mod tests;
