//! The sole retained instance map. Business codecs are supplied by composition.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::{
    App, AppContext as _, Entity, Window,
    component::dock::{BasePanelView, DockArea, DockLayout, PanelInfo, PanelState},
};
use serde_json::Value;

use crate::{
    HostScope, PanelKey, PanelKind, RestoreOutcome, RestoreRequest,
    dock::{placeholder::PlaceholderPanel, restore},
};

/// Bound by the actual feature owner to its original acquisition context.
pub type PanelFactory =
    dyn Fn(RestoreRequest, &mut Window, &mut App) -> RestoreOutcome + Send + Sync;

type Decoder = dyn Fn(HostScope, &Value) -> Result<PanelKey, String> + Send + Sync;
type Encoder = dyn Fn(&PanelKey) -> Result<Value, String> + Send + Sync;
type LeafValidator = dyn Fn(&PanelState) -> Result<(), String> + Send + Sync;
type PlaceholderBuilder =
    dyn Fn(&PanelState, Option<&PanelKey>, &mut App) -> Arc<dyn BasePanelView> + Send + Sync;

struct Codec {
    panel_name: String,
    decode: Arc<Decoder>,
    encode: Arc<Encoder>,
    factory: Option<Arc<PanelFactory>>,
}

pub struct PanelRegistry {
    scope: HostScope,
    panels: HashMap<PanelKey, Arc<dyn BasePanelView>>,
    codecs: HashMap<PanelKind, Codec>,
    validate_leaf: Arc<LeafValidator>,
    placeholder: Option<Arc<PlaceholderBuilder>>,
}

impl Default for PanelRegistry {
    fn default() -> Self {
        Self::new(HostScope::new())
    }
}

impl PanelRegistry {
    pub fn new(scope: HostScope) -> Self {
        Self {
            scope,
            panels: HashMap::new(),
            codecs: HashMap::new(),
            validate_leaf: Arc::new(|_| Ok(())),
            placeholder: None,
        }
    }

    pub fn scope(&self) -> HostScope {
        self.scope
    }

    /// Register a persisted kind/name claim once. Codecs are pure identity
    /// translations; they acquire no feature resources or command authority.
    pub fn register_kind<D, E>(
        &mut self,
        kind: PanelKind,
        panel_name: impl Into<String>,
        decode: D,
        encode: E,
    ) -> Result<(), String>
    where
        D: Fn(HostScope, &Value) -> Result<PanelKey, String> + Send + Sync + 'static,
        E: Fn(&PanelKey) -> Result<Value, String> + Send + Sync + 'static,
    {
        let panel_name = panel_name.into();
        if panel_name.is_empty()
            || panel_name.len() > 128
            || panel_name.chars().any(char::is_control)
            || matches!(panel_name.as_str(), "StackPanel" | "TabPanel")
        {
            return Err("invalid registered panel name".into());
        }
        if self.codecs.contains_key(&kind)
            || self
                .codecs
                .values()
                .any(|codec| codec.panel_name == panel_name)
        {
            return Err("duplicate panel kind or name claim".into());
        }
        self.codecs.insert(
            kind,
            Codec {
                panel_name,
                decode: Arc::new(decode),
                encode: Arc::new(encode),
                factory: None,
            },
        );
        Ok(())
    }

    /// Configure acquisition only after the kind's pure codec is registered.
    /// A factory is bound once; it confers no backend authority through a key.
    pub fn register_factory<F>(&mut self, kind: &PanelKind, factory: F) -> Result<(), String>
    where
        F: Fn(RestoreRequest, &mut Window, &mut App) -> RestoreOutcome + Send + Sync + 'static,
    {
        let codec = self
            .codecs
            .get_mut(kind)
            .ok_or("factory kind is not registered")?;
        if codec.factory.is_some() {
            return Err("duplicate panel factory".into());
        }
        codec.factory = Some(Arc::new(factory));
        Ok(())
    }

    pub(crate) fn factory(&self, kind: &PanelKind) -> Option<Arc<PanelFactory>> {
        self.codecs.get(kind)?.factory.clone()
    }

    /// Supply the existing owner's leaf syntax contract. Full workspace and
    /// resource authorization remain with that owner before restoration.
    pub fn set_leaf_validator<V>(&mut self, validator: V)
    where
        V: Fn(&PanelState) -> Result<(), String> + Send + Sync + 'static,
    {
        self.validate_leaf = Arc::new(validator);
    }

    pub fn set_placeholder_builder<B>(&mut self, build: B)
    where
        B: Fn(&PanelState, Option<&PanelKey>, &mut App) -> Arc<dyn BasePanelView>
            + Send
            + Sync
            + 'static,
    {
        self.placeholder = Some(Arc::new(build));
    }

    pub fn decode_key(&self, state: &PanelState) -> Result<Option<PanelKey>, String> {
        let PanelInfo::Panel(value) = &state.info else {
            return Err("invalid panel leaf".into());
        };
        if !state.children.is_empty() {
            return Err("invalid panel children".into());
        }
        if state.panel_name.is_empty()
            || state.panel_name.len() > 128
            || state.panel_name.chars().any(char::is_control)
            || matches!(state.panel_name.as_str(), "StackPanel" | "TabPanel")
            || serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > 16 * 1024)
        {
            return Err("invalid panel header or payload size".into());
        }
        let kind = PanelKind::new(
            value
                .get("kind")
                .and_then(Value::as_str)
                .ok_or("panel payload has no string kind")?,
        )?;
        // Shared wire syntax (including future `id` limits) applies even when
        // an injected codec omits validation. Its legacy projection is never
        // used to decide whether a registered kind is available.
        octarium_domain::workspace::decode_panel_payload(value)
            .map_err(|error| error.to_string())?;
        (self.validate_leaf)(state)?;
        let Some(codec) = self.codecs.get(&kind) else {
            return Ok(None);
        };
        if codec.panel_name != state.panel_name {
            return Err("panel name does not match registered kind".into());
        }
        let key = (codec.decode)(self.scope, value)?;
        if key.scope() != self.scope || key.kind() != &kind {
            return Err("decoded panel scope or kind mismatch".into());
        }
        Ok(Some(key))
    }

    pub fn encode_key(&self, key: &PanelKey) -> Result<PanelState, String> {
        if key.scope() != self.scope {
            return Err("foreign panel scope".into());
        }
        let codec = self
            .codecs
            .get(key.kind())
            .ok_or("unregistered panel kind")?;
        let state = PanelState {
            panel_name: codec.panel_name.clone(),
            children: vec![],
            info: PanelInfo::Panel((codec.encode)(key)?),
        };
        if self.decode_key(&state)?.as_ref() != Some(key) {
            return Err("panel codec does not round trip its key".into());
        }
        Ok(state)
    }

    /// Duplicate admission keeps the original retained view.
    pub fn register(&mut self, key: PanelKey, view: Arc<dyn BasePanelView>) -> bool {
        if key.scope() != self.scope || !self.codecs.contains_key(key.kind()) {
            return false;
        }
        match self.panels.entry(key) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(view);
                true
            }
            std::collections::hash_map::Entry::Occupied(_) => false,
        }
    }

    pub fn get(&self, key: &PanelKey) -> Option<&Arc<dyn BasePanelView>> {
        self.panels.get(key)
    }

    /// Removal follows actual feature acceptance, never a close request alone.
    pub fn remove(&mut self, key: &PanelKey) -> Option<Arc<dyn BasePanelView>> {
        self.panels.remove(key)
    }

    pub fn register_in_live_layout(
        &mut self,
        key: PanelKey,
        view: Arc<dyn BasePanelView>,
        area: &Entity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<bool, String> {
        if key.scope() != self.scope {
            return Err("foreign panel scope".into());
        }
        if self.panels.contains_key(&key) {
            return Ok(false);
        }
        if self.decode_key(&view.dump(cx))?.as_ref() != Some(&key) {
            return Err("replacement panel identity mismatch".into());
        }
        let (layout, replaced) = restore::live(self, area, Some((&key, &view)), cx)?;
        // New pages have no saved slot to replace. Rebuilding their existing
        // peers' groups here would introduce unrelated lifecycle transitions.
        if replaced {
            area.update(cx, |area, cx| area.set_center(layout, window, cx));
        }
        self.panels.insert(key, view);
        Ok(true)
    }

    pub fn restore_live(&self, area: &Entity<DockArea>, cx: &App) -> Result<DockLayout, String> {
        restore::live(self, area, None, cx).map(|(layout, _)| layout)
    }

    /// Reconstruct only after caller-owned canonical validation. This method
    /// obtains no resources; registered views are reused and missing leaves
    /// remain exact unavailable instances. Preflight precedes any construction.
    pub fn restore(&self, state: &PanelState, cx: &mut App) -> Result<DockLayout, String> {
        restore::saved(self, state, cx)
    }

    pub(crate) fn placeholder(
        &self,
        state: &PanelState,
        key: Option<&PanelKey>,
        cx: &mut App,
    ) -> Arc<dyn BasePanelView> {
        if let Some(build) = &self.placeholder {
            return build(state, key, cx);
        }
        let panel = cx.new(|cx| PlaceholderPanel {
            state: state.clone(),
            focus_handle: cx.focus_handle(),
        });
        gpui_kit::component::dock::panel_handle(panel)
    }
}
