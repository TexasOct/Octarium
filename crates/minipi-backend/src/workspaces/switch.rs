/// Preparation may be cancelled without releasing the outgoing workset. Once
/// committing begins, a partial stop failure retains the outgoing selection
/// and controller. The UI owns file/session approvals and exact acknowledgments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceSwitchPhase {
    Preparing,
    Committing,
}
