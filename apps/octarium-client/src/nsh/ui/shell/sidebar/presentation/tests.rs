use std::{collections::HashMap, path::Path};

use nsh_core::{ApproxTextEngine, Core, EllipsizeMode, MountItem, Size, element::Root};
use octarium_api::{BackendId, WorkspaceKey};
use octarium_domain::{
    settings::locale::SupportedLocale,
    workspace::{ProjectId, WorkspaceId},
};

use super::*;
use crate::nsh::ui::shell::sidebar::{
    binding::Target,
    summary::{GitFacts, Summary},
};

const TITLE: &str = "继续优化包含很长中文和 English words 的工作区标题";
const BRANCH: &str = "release/2026/very-long-feature-name";
const PROJECT: &str = "特别长的跨主机测试项目名称";
const HOST: &str = "very-long-hostname.workspace.example.local";
const WORKTREE: &str = "linked-worktree-for-the-release-2026-feature";
const SHORT_METADATA: [&str; 4] = ["main", "app", "mini.local", "feature"];
const LONG_METADATA: [&str; 4] = [BRANCH, PROJECT, HOST, WORKTREE];

#[derive(Clone, PartialEq, Props)]
struct FixtureProps {
    activity_view: Prop<bool>,
    short: Prop<bool>,
    width: Prop<f32>,
}

#[component]
fn Fixture(props: FixtureProps) -> impl IntoElement {
    let [branch, project, host, worktree] = if props.short.get() {
        SHORT_METADATA
    } else {
        LONG_METADATA
    };
    let row = signal(Row {
        service: None,
        request: 0,
        target: Target::Workspace(
            ProjectId::from_persisted_path(Path::new("/projects/fixture")).unwrap(),
            WorkspaceKey {
                backend: BackendId::parse("fixture").unwrap(),
                workspace: WorkspaceId::parse("worktree").unwrap(),
            },
        ),
        occurrence: 0,
        title: TITLE.into(),
        diagnostic: None,
        expanded: false,
        selected: true,
        summary: Some(Summary {
            daemon: host.into(),
            project: props.activity_view.get().then(|| project.into()),
            git: Some(GitFacts {
                branch: Some(branch.into()),
                worktree: Path::new("/worktrees").join(worktree),
            }),
            activity: Activity::Active,
        }),
        section_start: false,
    });
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    view()
        .w(px(props.width.get()))
        .child(row_content(row.read_only(), false, copy.read_only()))
}

#[test]
fn workspace_metadata_has_one_line_and_separate_text_bounds_in_both_views() {
    assert_metadata_layout(LONG_METADATA);
}

#[test]
fn short_workspace_metadata_keeps_even_gaps_without_stretching() {
    assert_metadata_layout(SHORT_METADATA);
}

fn assert_metadata_layout(captions: [&str; 4]) {
    let [branch_caption, _project, host, worktree] = captions;
    let short = captions == SHORT_METADATA;
    for width in [132.0, 244.0, 312.0] {
        for activity_view in [false, true] {
            let size = Size::new(px(400.0), px(120.0));
            let mut core = Core::new(ApproxTextEngine, size);
            core.set_components(nsh_base::registry());
            core.mount_root(&Root::new::<Fixture>(move || FixtureProps {
                activity_view: activity_view.into(),
                short: short.into(),
                width: width.into(),
            }));
            let mut texts = HashMap::new();
            for _ in 0..16 {
                core.run_component_tasks();
                let Some(batch) = core.commit() else { continue };
                for item in batch.items {
                    if let MountItem::Text { id, text, .. } = item {
                        let caption = text.text.to_string();
                        if caption == TITLE || captions.contains(&caption.as_str()) {
                            assert_eq!((text.max_lines, text.ellipsize), (1, EllipsizeMode::Tail));
                            texts.insert(caption, id);
                        }
                    }
                }
            }
            let measure = |caption: &str| core.measure(texts[caption]).unwrap();
            let title = measure(TITLE);
            let metadata = if activity_view {
                captions.to_vec()
            } else {
                vec![branch_caption, host, worktree]
            };
            let branch = measure(branch_caption);
            assert!(title.page.y.0 < branch.page.y.0);
            assert!(title.page.x.0 + title.frame.size.width.0 <= width + 0.5);
            let mut right = title.page.x.0;
            for (index, caption) in metadata.into_iter().enumerate() {
                let item = measure(caption);
                assert!(
                    (item.page.y.0 - branch.page.y.0).abs() <= 0.5,
                    "metadata wraps: {caption}"
                );
                assert!(
                    item.page.x.0 >= right - 0.5,
                    "metadata overlaps: {caption} at {width} pt"
                );
                if short && width == 312.0 && index != 0 {
                    let gap = item.page.x.0 - right;
                    assert!(gap <= 24.0, "unexpected gap before {caption}: {gap} pt");
                }
                right = item.page.x.0 + item.frame.size.width.0;
                assert!(
                    right <= width + 0.5,
                    "metadata leaves its cell: {caption} at {width} pt ({right})"
                );
            }
        }
    }
}
