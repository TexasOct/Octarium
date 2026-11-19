//! Agent, model and thinking choice menus plus attachment reading for the
//! pre-workspace draft composer.

use super::*;

pub(super) type SettingsRequest = (u64, ServiceId, ProjectId, Option<String>);

pub(super) struct ChoiceState {
    pub(super) target: Signal<Option<WorkspaceDraftTarget>>,
    pub(super) save_error: SaveFeedback,
    pub(super) dirty: Signal<bool>,
}

fn apply(state: &ChoiceState, edit: impl Fn(&mut WorkspaceDraftTarget) + 'static) -> Rc<dyn Fn()> {
    let ChoiceState {
        target,
        save_error,
        dirty,
    } = ChoiceState {
        target: state.target,
        save_error: state.save_error,
        dirty: state.dirty,
    };
    Rc::new(move || {
        let Some(mut next) = target.get_untracked() else {
            return;
        };
        edit(&mut next);
        dirty.set(true);
        target.set(Some(next));
        edited(save_error);
    })
}

pub(super) fn agent_choices(
    discovery: Signal<Discovery>,
    state: &ChoiceState,
    copy: Copy,
) -> Vec<ComposerPickerOption> {
    let Discovery::Ready(settings) = discovery.get() else {
        return Vec::new();
    };
    let selected = state.target.get().map(|target| agent_label(&target.agent));
    settings
        .agents
        .iter()
        .map(|option| {
            let key = option.key.clone();
            let available = option.available;
            ComposerPickerOption {
                id: key.clone(),
                label: option.name.clone(),
                description: if available {
                    None
                } else {
                    Some(
                        option
                            .unavailable_reason
                            .clone()
                            .unwrap_or_else(|| tr(copy, MessageId::WorkspaceDraftUnavailable)),
                    )
                },
                tooltip: None,
                aria_label: None,
                group: None,
                selected: selected.as_deref() == Some(option.key.as_str()),
                enabled: Rc::new(move || available),
                select: apply(state, move |target| {
                    target.agent = octarium_api::workspace::drafts::WorkspaceDraftAgent::Session {
                        agent: key.clone(),
                    };
                }),
            }
        })
        .collect()
}

pub(super) fn model_choices(
    discovery: Signal<Discovery>,
    state: &ChoiceState,
) -> Vec<ComposerPickerOption> {
    let Discovery::Ready(settings) = discovery.get() else {
        return Vec::new();
    };
    let selected = state.target.get().and_then(|target| target.settings.model);
    settings
        .settings
        .models
        .iter()
        .map(|option| {
            let model = WorkspaceDraftModel {
                provider: option.identity.provider.clone(),
                id: option.identity.id.clone(),
            };
            ComposerPickerOption {
                id: format!("{}/{}", model.provider, model.id),
                label: option.name.clone(),
                description: None,
                tooltip: None,
                aria_label: None,
                group: Some(model.provider.clone()),
                selected: selected.as_ref() == Some(&model),
                enabled: Rc::new(|| true),
                select: apply(state, move |target| {
                    target.settings.model = Some(model.clone());
                }),
            }
        })
        .collect()
}

pub(super) fn thinking_choices(
    discovery: Signal<Discovery>,
    state: &ChoiceState,
) -> Vec<ComposerPickerOption> {
    let Discovery::Ready(settings) = discovery.get() else {
        return Vec::new();
    };
    let selected = state
        .target
        .get()
        .and_then(|target| target.settings.thinking);
    settings
        .settings
        .levels
        .iter()
        .map(|level| {
            let value = level.0.clone();
            ComposerPickerOption {
                id: value.clone(),
                label: value.clone(),
                description: None,
                tooltip: None,
                aria_label: None,
                group: None,
                selected: selected.as_deref() == Some(value.as_str()),
                enabled: Rc::new(|| true),
                select: apply(state, move |target| {
                    target.settings.thinking = Some(value.clone());
                }),
            }
        })
        .collect()
}

pub(super) fn image_attachment(url: &str, label: &str) -> Option<WorkspaceDraftAttachment> {
    let rest = url.strip_prefix("data:")?;
    let (mime_type, data) = rest.split_once(";base64,")?;
    if mime_type.is_empty() || data.is_empty() {
        return None;
    }
    Some(WorkspaceDraftAttachment::Image {
        mime_type: mime_type.to_string(),
        data: data.to_string(),
        display_name: Some(label.to_string()),
    })
}

pub(super) fn local_path(url: &str) -> Option<PathBuf> {
    let rest = url
        .strip_prefix("file://localhost/")
        .or_else(|| url.strip_prefix("file:///"))?;
    Some(PathBuf::from(format!("/{rest}")))
}

pub(super) fn read_text_attachment(path: &PathBuf) -> Result<String, String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if metadata.len() > 4 * 1024 * 1024 {
        return Err(format!(
            "{} exceeds the 4 MiB attachment limit",
            path.display()
        ));
    }
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}
