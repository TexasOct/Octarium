//! Captured launch policy and independently returned native authority.
use super::*;

impl Worker {
    pub(super) fn thread_policy_params(&self) -> Value {
        let mut params = json!({"cwd":self.request.workspace,
            "sandbox":if self.workspace_write { "workspace-write" } else { "read-only" },
            "approvalPolicy":"never","approvalsReviewer":"user"});
        if self.workspace_write {
            params["config"] = json!({"sandbox_workspace_write.network_access":false,
                "sandbox_workspace_write.writable_roots":[]});
        }
        params
    }

    pub(super) fn validate_effective_policy(&self, result: &Value) -> Result<(), String> {
        let sandbox = &result["sandbox"];
        let expected = if self.workspace_write {
            "workspaceWrite"
        } else {
            "readOnly"
        };
        if result["approvalPolicy"] != "never"
            || result["approvalsReviewer"] != "user"
            || sandbox["type"] != expected
            || result["thread"]["ephemeral"] != false
        {
            return Err(format!(
                "Codex did not confirm the required persistent {expected}/never/user policy"
            ));
        }
        // Pinned schema defaults omitted networkAccess to false and roots to [].
        // Native workspace-write also includes its standard temporary roots.
        if sandbox
            .get("networkAccess")
            .is_some_and(|value| value != false)
        {
            return Err("Codex effective policy permits unexpected network access".into());
        }
        if self.workspace_write
            && let Some(roots) = sandbox.get("writableRoots")
        {
            let roots = roots
                .as_array()
                .ok_or("Codex effective policy has malformed writable roots")?;
            let workspace = std::fs::canonicalize(&self.request.workspace)
                .map_err(|_| "Codex launch workspace is unavailable")?;
            for root in roots {
                let path = root
                    .as_str()
                    .map(std::path::Path::new)
                    .filter(|path| path.is_absolute())
                    .and_then(|path| std::fs::canonicalize(path).ok())
                    .ok_or("Codex effective policy has an unverified writable root")?;
                if !path.starts_with(&workspace) {
                    return Err("Codex effective policy adds a foreign writable root".into());
                }
            }
        }
        Ok(())
    }
}
