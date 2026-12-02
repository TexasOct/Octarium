use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;

use octarium_domain::workspace::WorkspaceFileId;
use tempfile::tempdir;

use super::*;

#[test]
fn rename_and_delete_preserve_containment_and_no_overwrite() {
    let outside = tempdir().unwrap();
    let root = tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), "keep").unwrap();
    fs::write(root.path().join("alpha.txt"), "hello").unwrap();
    fs::write(root.path().join("taken.txt"), "existing").unwrap();
    fs::create_dir_all(root.path().join("dir/sub")).unwrap();
    fs::write(root.path().join("dir/sub/nested.txt"), "nested").unwrap();
    #[cfg(unix)]
    {
        symlink(
            outside.path().join("secret.txt"),
            root.path().join("link-file"),
        )
        .unwrap();
        symlink(outside.path(), root.path().join("link-dir")).unwrap();
    }

    let service = WorkspaceService::new(root.path()).unwrap();

    // Rename file cleanly within parent.
    let alpha = WorkspaceFileId::new("alpha.txt").unwrap();
    let beta = service.rename_entry(&alpha, "beta.txt").unwrap();
    assert_eq!(beta.as_path(), Path::new("beta.txt"));
    assert!(!root.path().join("alpha.txt").exists());
    assert_eq!(
        fs::read_to_string(root.path().join("beta.txt")).unwrap(),
        "hello"
    );

    // Refuse overwriting an existing target.
    assert!(matches!(
        service.rename_entry(&beta, "taken.txt"),
        Err(FileOperationError::WriteFailed(_))
    ));
    assert_eq!(
        fs::read_to_string(root.path().join("taken.txt")).unwrap(),
        "existing"
    );

    // Refuse invalid / escaping names and absolute paths.
    assert_eq!(
        service.rename_entry(&beta, "../escape"),
        Err(FileOperationError::Denied)
    );
    assert_eq!(
        service.rename_entry(&beta, "a/b"),
        Err(FileOperationError::Denied)
    );
    assert!(WorkspaceFileId::new("").is_err());
    let abs = WorkspaceFileId::from_absolute_path(root.path().join("beta.txt")).unwrap();
    assert_eq!(
        service.rename_entry(&abs, "x"),
        Err(FileOperationError::Denied)
    );
    assert_eq!(service.delete_entry(&abs), Err(FileOperationError::Denied));

    #[cfg(unix)]
    {
        // Deleting a symlink removes only the link, never the outside target.
        let link = WorkspaceFileId::new("link-file").unwrap();
        service.delete_entry(&link).unwrap();
        assert!(!root.path().join("link-file").exists());
        assert_eq!(
            fs::read_to_string(outside.path().join("secret.txt")).unwrap(),
            "keep"
        );

        // Operating through a symlinked directory pointing outside workspace is refused.
        let outside_child = WorkspaceFileId::new("link-dir/secret.txt").unwrap();
        assert_eq!(
            service.delete_entry(&outside_child),
            Err(FileOperationError::Denied)
        );
        assert_eq!(
            service.rename_entry(&outside_child, "renamed.txt"),
            Err(FileOperationError::Denied)
        );
        assert!(outside.path().join("secret.txt").exists());
    }

    // Rename directory, then delete recursively.
    let dir = WorkspaceFileId::new("dir").unwrap();
    let dir2 = service.rename_entry(&dir, "dir2").unwrap();
    assert_eq!(dir2.as_path(), Path::new("dir2"));
    assert!(root.path().join("dir2/sub/nested.txt").exists());
    service.delete_entry(&dir2).unwrap();
    assert!(!root.path().join("dir2").exists());
    assert_eq!(
        service.delete_entry(&dir2),
        Err(FileOperationError::Missing)
    );
}
