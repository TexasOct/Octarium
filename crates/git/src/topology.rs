//! Bounded branch ancestry observations. Git has no branch creation history:
//! parents here are inferred from shared commit ancestry, not reflog guesses.
use octarium_api::{BackendError, git::*};

use super::{GitController, Operation, parse, process};

const MAX_BRANCHES: usize = 24;
const MAX_WORKTREES: usize = 64;
const MAX_COMMITS: usize = 100;
const FORMAT: &str = "--format=%H%x00%P%x00%ct%x00%an%x00%s";

pub(super) fn read_commit(
    op: &Operation<'_>,
    root: &std::path::Path,
    oid: &str,
) -> Result<GitCommit, BackendError> {
    parse::log(&op.read(
        root,
        &[
            "log",
            "-1",
            "-z",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--no-decorate",
            "--encoding=UTF-8",
            FORMAT,
            oid,
            "--",
        ],
    )?)?
    .pop()
    .ok_or_else(parse::malformed)
}

impl GitController {
    pub(super) fn read_topology(
        &self,
        op: &Operation<'_>,
        branches: &[GitBranch],
        default_ref: Option<&str>,
    ) -> Result<GitBranchTopology, BackendError> {
        let root = &self.repository.worktree_root;
        let baseline = default_ref
            .and_then(|reference| branches.iter().find(|branch| branch.reference == reference))
            .or_else(|| {
                [
                    "refs/remotes/origin/main",
                    "refs/heads/main",
                    "refs/remotes/origin/master",
                    "refs/heads/master",
                ]
                .into_iter()
                .find_map(|name| branches.iter().find(|b| b.reference == name))
            })
            .or_else(|| branches.iter().find(|b| b.current))
            .or_else(|| branches.first());
        let Some(baseline) = baseline else {
            return Ok(GitBranchTopology {
                baseline: None,
                nodes: vec![],
                worktrees: vec![],
                limited: false,
            });
        };
        let mut ordered = vec![baseline];
        ordered.extend(
            branches
                .iter()
                .filter(|b| b.reference != baseline.reference),
        );
        let mut limited = ordered.len() > MAX_BRANCHES;
        ordered.truncate(MAX_BRANCHES);
        let counts = |a: &str, b: &str| -> Result<(u64, u64), BackendError> {
            let range = format!("{a}...{b}");
            let bytes = op.read(root, &["rev-list", "--left-right", "--count", &range, "--"])?;
            let mut fields = process::text(&bytes)?.split_ascii_whitespace();
            let mut next = || {
                fields
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(parse::malformed)
            };
            Ok((next()?, next()?))
        };
        let mut ranks = ordered
            .into_iter()
            .map(|b| Ok((b, counts(&baseline.oid, &b.oid)?)))
            .collect::<Result<Vec<_>, BackendError>>()?;
        ranks[1..].sort_by_key(|(branch, (_, ahead))| (*ahead, branch.remote, &branch.reference));
        let mut nodes = Vec::new();
        for (index, (branch, (_, rank))) in ranks.iter().enumerate() {
            let tip = read_commit(op, root, &branch.oid)?;
            if index == 0 {
                nodes.push(GitBranchNode {
                    branch: (*branch).clone(),
                    tip,
                    parent: None,
                    base: None,
                    ahead: Some(0),
                    behind: Some(0),
                    commits: vec![],
                });
                continue;
            }
            let merge_base = |other: &GitBranch| -> Result<Option<String>, BackendError> {
                let output = op.run(
                    root,
                    &process::arguments(&["merge-base", &other.oid, &branch.oid]),
                    &[],
                )?;
                if output.code == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
                    return Ok(None);
                }
                Ok(Some(process::text(&output.success()?)?.trim().to_owned()))
            };
            let mut parent = baseline;
            let mut base = merge_base(baseline)?;
            // Compare only the closest earlier candidates by baseline rank.
            // Strictly lower rank forbids cycles, including identical tips.
            for (candidate, _) in ranks[1..index]
                .iter()
                .rev()
                .filter(|(candidate, (_, n))| candidate.oid != branch.oid && n < rank)
                .take(4)
            {
                let Some(candidate_base) = merge_base(candidate)? else {
                    continue;
                };
                if base.as_deref() == Some(&candidate_base) {
                    continue;
                }
                if let Some(old) = &base
                    && !self.is_ancestor(op, old, &candidate_base)?
                {
                    continue;
                }
                base = Some(candidate_base);
                parent = candidate;
            }
            let (base_commit, commits, ahead, behind) = if let Some(base) = base {
                let (behind, ahead) = counts(&parent.oid, &branch.oid)?;
                let range = format!("{base}..{}", branch.oid);
                let limit = format!("--max-count={}", MAX_COMMITS + 1);
                let mut commits = parse::log(&op.read(
                    root,
                    &[
                        "log",
                        "--first-parent",
                        "--topo-order",
                        &limit,
                        "-z",
                        FORMAT,
                        &range,
                        "--",
                    ],
                )?)?;
                limited |= commits.len() > MAX_COMMITS;
                commits.truncate(MAX_COMMITS);
                (
                    Some(read_commit(op, root, &base)?),
                    commits,
                    Some(ahead),
                    Some(behind),
                )
            } else {
                (None, vec![], None, None)
            };
            nodes.push(GitBranchNode {
                branch: (*branch).clone(),
                tip,
                parent: base_commit.as_ref().map(|_| parent.reference.clone()),
                base: base_commit,
                ahead,
                behind,
                commits,
            });
        }
        let mut worktrees = super::read_worktrees(op, &self.repository)?;
        limited |= worktrees.len() > MAX_WORKTREES;
        worktrees.truncate(MAX_WORKTREES);
        Ok(GitBranchTopology {
            baseline: Some(baseline.reference.clone()),
            nodes,
            worktrees,
            limited,
        })
    }

    pub(super) fn is_ancestor(
        &self,
        op: &Operation<'_>,
        base: &str,
        tip: &str,
    ) -> Result<bool, BackendError> {
        let output = op.run(
            &self.repository.worktree_root,
            &process::arguments(&["merge-base", "--is-ancestor", base, tip]),
            &[],
        )?;
        if output.code == Some(1) && output.stderr.is_empty() {
            return Ok(false);
        }
        output.success()?;
        Ok(true)
    }
}
