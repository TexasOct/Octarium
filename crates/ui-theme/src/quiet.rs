//! Quiet 主题的**投影取值**（工具包无关）。
//!
//! 本模块只保存旧 Quiet 皮肤在明暗两套下的 27 个语义 role 取值，以及 raised／hover
//! 两个中间填色——这是"渲染器怎么画"，不是"用户选了什么"。
//!
//! 用户可选的预设身份与强调色取值属于 **client 设置**：见
//! `octarium_domain::settings::appearance`（`ThemePreset::palette()` 与
//! `PRESET_PALETTES`）。本模块不复制那份表，只消费它的角色位置（canvas／pane／…）。
//!
//! 边界：不引入框架类型、不做颜色计算、不序列化、不读偏好。Modern 契约
//! （[`crate::design`]）是独立取值域，两者不互相推导；不要在本模块加第二个调色板所有者。

/// Quiet 语义 role 的取值顺序，与 `palette::theme_config_wire` 的解构顺序一致：
/// canvas、text、sidebar、pane、chrome、inset、supporting text、line、soft line、
/// secondary、secondary hover、on secondary、success、success hover、on success、
/// warning、warning hover、on warning、danger、danger hover、on danger、info、
/// info hover、on info、scrollbar、scrollbar hover、overlay。
pub type QuietRoles = [&'static str; 27];

/// 浅色 Quiet 角色表。
pub const LIGHT_ROLES: QuietRoles = [
    "#E5E9EF", // canvas
    "#252A32", // text
    "#F1F3F5", // sidebar
    "#FAFBFC", // pane
    "#F5F6F8", // chrome
    "#F1F3F6", // inset
    "#5C6573", // supporting text
    "#D5DAE1", // line
    "#E4E8ED", // soft line
    "#4A635D",
    "#3D5651",
    "#FFFFFF",
    "#306E55", // Quiet green darkened for readable composited status chips
    "#0A5D25",
    "#FFFFFF",
    "#795900",
    "#694D00",
    "#FFFFFF",
    "#A44145",
    "#A80710",
    "#FFFFFF",
    "#00639A",
    "#005686",
    "#FFFFFF",
    "#8A938E",
    "#6F7974",
    "#0000001F",
];

/// 深色 Quiet 角色表。
pub const DARK_ROLES: QuietRoles = [
    "#121418", // canvas
    "#E4E8EF", // text
    "#171A1F", // sidebar
    "#1A1D22", // pane
    "#1E2126", // chrome
    "#1F232A", // inset
    "#A9B2C1", // supporting text
    "#353C46", // line
    "#2B3139", // soft line
    "#B1CCCA",
    "#C0DAD8",
    "#1C3534",
    "#8FC8AA",
    "#ADE3B6",
    "#00391A",
    "#F3C04E",
    "#FFD069",
    "#402D00",
    "#E4A09D",
    "#FFC5BE",
    "#690005",
    "#94CCFF",
    "#AED8FF",
    "#003353",
    "#5D6661",
    "#76807B",
    "#00000066",
];

/// 浅色的 `[raised, hover]` 中间填色。
pub const LIGHT_RAISED_HOVER: [&str; 2] = ["#EBEDF1", "#E4E7EC"];

/// 深色的 `[raised, hover]` 中间填色。
pub const DARK_RAISED_HOVER: [&str; 2] = ["#282D35", "#303640"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_tables_are_complete_hex_colors() {
        for (name, roles) in [("light", LIGHT_ROLES), ("dark", DARK_ROLES)] {
            for (index, role) in roles.iter().enumerate() {
                assert!(
                    role.starts_with('#'),
                    "{name} role {index} is not a hex color"
                );
                assert!(
                    role.len() == 7 || role.len() == 9,
                    "{name} role {index} has {} characters",
                    role.len()
                );
                assert!(
                    role[1..].chars().all(|c| c.is_ascii_hexdigit()),
                    "{name} role {index} has non-hex digits"
                );
            }
        }
        for (name, pair) in [("light", LIGHT_RAISED_HOVER), ("dark", DARK_RAISED_HOVER)] {
            assert!(
                pair.iter()
                    .all(|color| color.len() == 7 && color.starts_with('#'))
            );
            assert_ne!(pair[0], pair[1], "{name} raised and hover must differ");
        }
    }

    #[test]
    fn light_and_dark_canvases_differ() {
        assert_ne!(LIGHT_ROLES[0], DARK_ROLES[0]);
    }
}
