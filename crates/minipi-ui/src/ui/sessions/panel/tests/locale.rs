use super::{TestAppContext, activate, focus_composer, setup};
use crate::domain::settings::locale::SupportedLocale;

#[gpui_kit::test]
async fn locale_switch_keeps_panel_widgets_and_updates_app_placeholder(cx: &mut TestAppContext) {
    let (_, panel, cx) = setup(cx, 2);
    activate(&panel, true, cx);
    focus_composer(&panel, cx);
    panel.update_in(cx, |panel, window, cx| {
        let scroller = panel.scroller.entity_id();
        panel.composer.update(cx, |composer, cx| {
            composer.set_value("draft survives".to_owned(), window, cx);
        });
        panel.set_locale(SupportedLocale::ZhCn, window, cx);
        assert_eq!(panel.scroller.entity_id(), scroller);
        assert_eq!(panel.composer.read(cx).value().as_ref(), "draft survives");
        assert_eq!(
            panel.text(crate::i18n::message::MessageId::SessionComposerPlaceholder),
            "给 Pi 发送消息或输入队列指令"
        );
    });
}
