use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use super::*;

#[gpui_kit::test]
fn inactive_candidate_does_no_listing_until_first_activation(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let service =
        WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(vec![file("first.txt")])
        });
    let (host, cx) = cx.add_window_view(|window, cx| Harness {
        navigator: cx.new(|cx| {
            FilesNavigator::new_inactive(service, "root", [], Rc::new(|_, _, _| {}), window, cx)
                .unwrap()
        }),
    });
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_active(true, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    navigator.read_with(cx, |navigator, _| {
        assert!(
            navigator
                .model
                .node(&FilesTreePath::entry("first.txt").unwrap())
                .is_some()
        )
    });
}

#[gpui_kit::test]
fn hidden_changes_are_bounded_and_do_not_read_or_commit_tree(cx: &mut TestAppContext) {
    let (_, _, navigator, _, cx) = manual_navigator(cx, vec![]);
    complete(&navigator, take(&navigator, cx), vec![file("keep.txt")], cx);
    let commits = navigator.read_with(cx, |navigator, _| navigator.projection_commits);
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.set_visible(false, window, cx);
        for ix in 0..10_000 {
            navigator.apply_changes(
                crate::DirectoryChanges::new(vec![format!("dir-{ix}").into()], false, None),
                window,
                cx,
            );
        }
        assert!(navigator.take_manual_requests().is_empty());
        assert_eq!(navigator.projection_commits, commits);
        let pending = navigator.watch_pending.as_ref().unwrap();
        assert!(pending.all);
        assert!(pending.directories.is_empty());
        navigator.set_visible(true, window, cx);
    });
    let request = take(&navigator, cx);
    complete(
        &navigator,
        request,
        vec![file("keep.txt"), file("added.txt")],
        cx,
    );
    navigator.read_with(cx, |navigator, _| {
        assert_eq!(navigator.projection_commits, commits + 1);
        assert!(navigator.watch_pending.is_none());
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(1usize).label(), Some("added.txt"));
    });
}

#[gpui_kit::test]
fn same_structure_and_metadata_changes_do_not_recommit_tree(cx: &mut TestAppContext) {
    let (_, _, navigator, _, cx) = manual_navigator(cx, vec![]);
    complete(&navigator, take(&navigator, cx), vec![file("keep.txt")], cx);
    let commits = navigator.read_with(cx, |navigator, _| navigator.projection_commits);
    for _ in 0..3 {
        navigator.update_in(cx, |navigator, window, cx| {
            navigator.apply_changes(
                crate::DirectoryChanges::new(vec!["".into()], false, None),
                window,
                cx,
            );
            assert_eq!(
                navigator.projection_commits, commits,
                "refresh keeps usable rows"
            );
        });
        let mut changed = file("keep.txt");
        changed.size = Some(100);
        changed.modified = Some(200);
        complete(&navigator, take(&navigator, cx), vec![changed], cx);
        navigator.read_with(cx, |navigator, _| {
            assert_eq!(navigator.projection_commits, commits)
        });
    }
    navigator.update_in(cx, |navigator, window, cx| {
        navigator.apply_changes(
            crate::DirectoryChanges::new(vec!["".into()], false, None),
            window,
            cx,
        )
    });
    let mut symlink = file("keep.txt");
    symlink.is_symlink = true;
    complete(&navigator, take(&navigator, cx), vec![symlink], cx);
    navigator.read_with(cx, |navigator, _| {
        assert_eq!(navigator.projection_commits, commits + 1)
    });
}

type Wake = Arc<dyn Fn() + Send + Sync>;
#[derive(Default)]
struct Mailbox {
    ready: Option<crate::DirectoryChanges>,
    wake: Option<Wake>,
    polls: usize,
    scope: Vec<std::path::PathBuf>,
}
struct Watch(Arc<Mutex<Mailbox>>);
impl crate::DirectoryWatch for Watch {
    fn poll(&mut self) -> Option<crate::DirectoryChanges> {
        let mut mailbox = self.0.lock().unwrap();
        mailbox.polls += 1;
        mailbox.ready.take()
    }
    fn set_wake(&mut self, wake: Wake) {
        self.0.lock().unwrap().wake = Some(wake);
    }
    fn set_directories(&mut self, directories: Vec<std::path::PathBuf>) {
        self.0.lock().unwrap().scope = directories;
    }
}

#[gpui_kit::test]
fn mailbox_wakes_only_on_events_and_scope_follows_disclosure(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let mailbox = Arc::new(Mutex::new(Mailbox::default()));
    let watched = mailbox.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let service = WorkspaceService::new(
        octarium_domain::workspace::WorkspaceId::new(),
        move |path| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(if path.as_os_str().is_empty() {
                vec![directory("src"), directory("closed")]
            } else {
                vec![]
            })
        },
    )
    .with_watch(move || Ok(Box::new(Watch(watched.clone()))));
    let (host, cx) = cx.add_window_view(|window, cx| Harness {
        navigator: cx.new(|cx| {
            FilesNavigator::new(service, "root", [], Rc::new(|_, _, _| {}), window, cx).unwrap()
        }),
    });
    cx.run_until_parked();
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    assert_eq!(
        mailbox.lock().unwrap().scope,
        vec![std::path::PathBuf::new()]
    );
    for _ in 0..100 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(
        mailbox.lock().unwrap().polls,
        0,
        "no timer drains an idle mailbox"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    tree_event(&navigator, &FilesTreePath::entry("src").unwrap(), true, cx);
    cx.run_until_parked();
    assert_eq!(
        mailbox.lock().unwrap().scope,
        vec![std::path::PathBuf::new(), "src".into()]
    );
    tree_event(&navigator, &FilesTreePath::entry("src").unwrap(), false, cx);
    cx.run_until_parked();
    assert_eq!(
        mailbox.lock().unwrap().scope,
        vec![std::path::PathBuf::new()]
    );
    let wake = {
        let mut mailbox = mailbox.lock().unwrap();
        mailbox.ready = Some(crate::DirectoryChanges::new(vec!["".into()], false, None));
        mailbox.wake.clone().unwrap()
    };
    wake();
    cx.run_until_parked();
    assert_eq!(mailbox.lock().unwrap().polls, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[gpui_kit::test]
fn listing_dispatch_has_two_request_limit_and_discards_stale_queue(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let service = WorkspaceService::new(octarium_domain::workspace::WorkspaceId::new(), |path| {
        Ok(if path.as_os_str().is_empty() {
            (0..8).map(|ix| directory(&format!("dir-{ix}"))).collect()
        } else {
            vec![]
        })
    });
    let (host, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new(
                service,
                "root",
                (0..8).map(|ix| WorkspaceFileId::new(format!("dir-{ix}")).unwrap()),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        navigator.update(cx, |navigator, _| {
            navigator.held_outcomes = Some(RefCell::new(vec![]))
        });
        Harness { navigator }
    });
    let navigator = host.read_with(cx, |host, _| host.navigator.clone());
    cx.run_until_parked();
    navigator.update_in(cx, |navigator, window, cx| {
        let root = navigator
            .held_outcomes
            .as_ref()
            .unwrap()
            .borrow_mut()
            .pop()
            .unwrap();
        navigator.apply_outcome(root, window, cx);
        assert_eq!(navigator.tasks.len(), 2);
        assert_eq!(navigator.queued.len(), 6);
        // Reopening an in-flight directory queues the new generation instead
        // of replacing/cancelling its physical job or consuming another slot.
        let path = FilesTreePath::entry("dir-0").unwrap();
        let id = navigator
            .paths_by_id
            .iter()
            .find(|(_, candidate)| **candidate == path)
            .unwrap()
            .0
            .clone();
        let old = navigator.tasks[&path].0;
        navigator.handle_tree_event(&TreeEvent::Collapsed(id.clone()), window, cx);
        navigator.handle_tree_event(&TreeEvent::Expanded(id), window, cx);
        assert_eq!(navigator.tasks[&path].0, old);
        assert_ne!(navigator.queued[&path].generation, old);
        assert_eq!(navigator.tasks.len(), 2);
        navigator.set_active(false, window, cx);
        assert!(navigator.tasks.is_empty());
        assert!(navigator.queued.is_empty());
    });
}
