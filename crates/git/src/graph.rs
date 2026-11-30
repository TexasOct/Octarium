//! Read-only history traversal on immutable, daemon-resolved branch tips.
use octarium_api::{
    error::{BackendError, ErrorCode},
    git::{GitBranch, GitCommit, GitGraphCursor, GitGraphPage, GitGraphQuery, GitObservation},
};

use super::{GitCancellation, GitController, Operation, parse, process, read_branches};

const MAX_PAGE: u32 = 200;
const SEARCH_BATCH: u32 = 200;
const SEARCH_BATCHES: u32 = 5;
const MAX_SEARCH_BYTES: usize = 256;

impl GitController {
    pub fn graph(
        &self,
        query: &GitGraphQuery,
        cancel: &GitCancellation,
    ) -> Result<GitObservation<GitGraphPage>, BackendError> {
        self.observe_with(cancel, |op| {
            if !(1..=MAX_PAGE).contains(&query.limit)
                || query
                    .filter
                    .search
                    .as_ref()
                    .is_some_and(|s| s.len() > MAX_SEARCH_BYTES)
            {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "invalid Git graph page size or search length",
                ));
            }
            let mut branches = read_branches(op, &self.repository)?;
            let default_ref = branches
                .iter()
                .find(|branch| branch.reference == "refs/remotes/origin/HEAD")
                .and_then(|branch| branch.symbolic_target.clone());
            branches.retain(|branch| branch.symbolic_target.is_none());
            if query.topology {
                let topology = self.read_topology(op, &branches, default_ref.as_deref())?;
                return Ok(GitGraphPage {
                    branches,
                    commits: Vec::new(),
                    next: None,
                    topology: Some(topology),
                });
            }
            let tips = self.graph_tips(op, query, &branches)?;
            let offset = match &query.cursor {
                None => 0,
                Some(cursor) if cursor.filter == query.filter && cursor.tips == tips => {
                    cursor.offset
                }
                Some(_) => {
                    return Err(BackendError::new(
                        ErrorCode::Rejected,
                        "Git graph changed; reload its first page",
                    ));
                }
            };
            let (commits, next) = if tips.is_empty() {
                (vec![], None)
            } else {
                self.walk_graph(op, query, &tips, offset)?
            };
            Ok(GitGraphPage {
                branches,
                commits,
                topology: None,
                next: next.map(|offset| GitGraphCursor {
                    filter: query.filter.clone(),
                    tips,
                    offset,
                }),
            })
        })
    }

    fn graph_tips(
        &self,
        op: &Operation<'_>,
        query: &GitGraphQuery,
        branches: &[GitBranch],
    ) -> Result<Vec<String>, BackendError> {
        if let Some(branch) = &query.filter.branch {
            return branches
                .iter()
                .find(|b| &b.reference == branch)
                .map(|b| vec![b.oid.clone()])
                .ok_or_else(|| {
                    BackendError::new(ErrorCode::InvalidInput, "Git branch no longer exists")
                });
        }
        let output = op.run(
            &self.repository.worktree_root,
            &process::arguments(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]),
            &[],
        )?;
        let mut tips = branches.iter().map(|b| b.oid.clone()).collect::<Vec<_>>();
        if output.code != Some(1) || !output.stderr.is_empty() {
            let bytes = output.success()?;
            let oid = process::text(&bytes)?.trim();
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err(parse::malformed());
            }
            tips.push(oid.to_owned());
        }
        tips.sort_unstable();
        tips.dedup();
        Ok(tips)
    }

    fn walk_graph(
        &self,
        op: &Operation<'_>,
        query: &GitGraphQuery,
        tips: &[String],
        mut offset: u32,
    ) -> Result<(Vec<GitCommit>, Option<u32>), BackendError> {
        let search = query
            .filter
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);
        let (batch, batches) = if search.is_some() {
            (SEARCH_BATCH, SEARCH_BATCHES)
        } else {
            (query.limit + 1, 1)
        };
        let mut commits = Vec::new();
        // Send only daemon-resolved OIDs over stdin, not user revision syntax
        // and not thousands of command-line arguments for larger repositories.
        let input = tips.join("\n") + "\n";
        for _ in 0..batches {
            let skip = format!("--skip={offset}");
            let count = format!("--max-count={batch}");
            let format = if search.is_some() {
                "--format=%H%x00%P%x00%ct%x00%an%x00%s%x00%ae%x00%B"
            } else {
                "--format=%H%x00%P%x00%ct%x00%an%x00%s"
            };
            let mut args = vec!["log", "--topo-order", "-z", &skip, &count, format];
            if query.filter.first_parent {
                args.push("--first-parent");
            }
            args.extend(["--stdin", "--"]);
            let bytes = op
                .run(
                    &self.repository.worktree_root,
                    &process::arguments(&args),
                    input.as_bytes(),
                )?
                .success()?;
            let rows = parse::graph_log(&bytes, search.as_deref())?;
            let complete = rows.len() < batch as usize;
            for row in rows {
                if let Some(commit) = row {
                    if commits.len() == query.limit as usize {
                        return Ok((commits, Some(offset)));
                    }
                    commits.push(commit);
                }
                offset = offset.checked_add(1).ok_or_else(parse::malformed)?;
            }
            if complete {
                return Ok((commits, None));
            }
        }
        Ok((commits, Some(offset)))
    }
}
