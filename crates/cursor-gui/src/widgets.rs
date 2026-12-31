use cursor_core::{
    ButtonAction, Config, CursorKind, MotionCurve, MotionEventKind, MotionRegistry, MotionStyle,
};
use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::md3_theme::{curve_preview, md3_card, md3_switch_row, semibold_family, Md3Tokens};
#[cfg(any(windows, target_os = "macos"))]
use crate::HotkeySlot;

pub(crate) fn page_heading(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(21.0)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
    ui.add_space(6.0);
}

pub(crate) fn field_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(13.5)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
}

pub(crate) fn animation_header(ui: &mut egui::Ui, title: &str, subtitle: &str, tokens: Md3Tokens) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(16.0)
                .family(semibold_family())
                .color(tokens.primary),
        );
        if !subtitle.is_empty() {
            ui.label(
                egui::RichText::new(subtitle)
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );
        }
    });
    ui.add_space(4.0);
}

pub(crate) fn section_caption(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .family(semibold_family())
            .color(tokens.primary),
    );
    ui.add_space(6.0);
}

pub(crate) fn sub_tab_bar<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    items: &[(T, &str)],
    tokens: Md3Tokens,
) {
    egui::Frame::new()
        .fill(tokens.surface_container)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 2.0).max(160.0);
            let gap = 4.0;
            let count = items.len().max(1) as f32;
            let tab_w = ((inner_w - gap * (count - 1.0)) / count).max(64.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(value, label) in items {
                    let selected = *active == value;
                    let fill = if selected {
                        tokens.primary
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        tokens.on_primary
                    } else {
                        tokens.on_surface_variant
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(12.5)
                            .family(semibold_family())
                            .color(fg),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(16))
                    .min_size(egui::vec2(tab_w, 30.0));
                    if ui.add(btn).clicked() && !selected {
                        *active = value;
                    }
                }
            });
        });
}

pub(crate) fn sub_tab_bar_compact<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    items: &[(T, &str)],
    tokens: Md3Tokens,
) {
    egui::Frame::new()
        .fill(tokens.surface_container)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(15))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 2.0).max(160.0);
            let gap = 3.0;
            let count = items.len().max(1) as f32;
            let tab_w = ((inner_w - gap * (count - 1.0)) / count).max(52.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(value, label) in items {
                    let selected = *active == value;
                    let fill = if selected {
                        tokens.primary
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        tokens.on_primary
                    } else {
                        tokens.on_surface_variant
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(11.5)
                            .family(semibold_family())
                            .color(fg),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(12))
                    .min_size(egui::vec2(tab_w, 23.0));
                    if ui.add(btn).clicked() && !selected {
                        *active = value;
                    }
                }
            });
        });
}

pub(crate) fn slider_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .color(tokens.on_surface_variant),
    );
}

pub(crate) fn chip_button(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    tokens: Md3Tokens,
) -> egui::Response {
    chip_button_enabled(ui, selected, true, label, tokens)
}

pub(crate) fn chip_button_enabled(
    ui: &mut egui::Ui,
    selected: bool,
    enabled: bool,
    label: &str,
    tokens: Md3Tokens,
) -> egui::Response {
    let fill = if selected {
        tokens.primary
    } else {
        tokens.surface_container
    };
    let fg = if selected {
        tokens.on_primary
    } else {
        tokens.on_surface
    };
    let stroke = if selected {
        Stroke::NONE
    } else {
        Stroke::new(1.0_f32, tokens.outline_variant)
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(label).size(12.5).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(16)),
    )
}

pub(crate) fn outlined_action_button(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    radius: u8,
    tokens: Md3Tokens,
    enabled: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        ui.add_sized(
            size,
            egui::Button::new(
                egui::RichText::new(label)
                    .size(12.0)
                    .color(tokens.on_surface),
            )
            .fill(tokens.surface_container)
            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
            .corner_radius(CornerRadius::same(radius)),
        )
    })
    .inner
}

pub(crate) fn primary_action_button(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    radius: u8,
    tokens: Md3Tokens,
    enabled: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        ui.add_sized(
            size,
            egui::Button::new(
                egui::RichText::new(label)
                    .size(12.0)
                    .family(semibold_family())
                    .color(tokens.on_primary),
            )
            .fill(tokens.primary)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(radius)),
        )
    })
    .inner
}

pub(crate) fn cursor_kind_label(kind: CursorKind) -> &'static str {
    kind.display_name_zh()
}

pub(crate) fn curve_label(curve: MotionCurve) -> &'static str {
    match curve {
        MotionCurve::Linear => "线性 Linear",
        MotionCurve::EaseOutCubic => "柔缓减速 EaseOut",
        MotionCurve::EaseInOutQuad => "平滑过渡 EaseInOut",
        MotionCurve::SpringSnappy => "清脆弹簧 Spring",
        MotionCurve::SpringBouncy => "Q 弹过冲 Bouncy",
    }
}

#[allow(clippy::too_many_arguments)]
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn hotkey_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    slot: HotkeySlot,
    value: &mut String,
    default_value: &str,
    recording: &mut Option<HotkeySlot>,
    dirty: &mut bool,
    tokens: Md3Tokens,
) {
    let is_recording = *recording == Some(slot);
    let left_w = (ui.available_width() - 236.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.label(
                    egui::RichText::new(title)
                        .size(13.5)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(subtitle)
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if chip_button(ui, false, "默认", tokens).clicked() && value != default_value {
                *value = default_value.to_owned();
                *recording = None;
                *dirty = true;
            }
            if chip_button(ui, false, "清除", tokens).clicked() && !value.is_empty() {
                value.clear();
                *recording = None;
                *dirty = true;
            }
            let btn_label = if is_recording {
                "请按键…".to_owned()
            } else if value.trim().is_empty() {
                "未设置".to_owned()
            } else {
                display_hotkey(value)
            };
            if chip_button(ui, is_recording, &btn_label, tokens).clicked() {
                if is_recording {
                    *recording = None;
                } else {
                    *recording = Some(slot);
                }
            }
        });
    });
}

#[cfg(target_os = "macos")]
fn display_hotkey(spec: &str) -> String {
    let mut control = false;
    let mut option = false;
    let mut shift = false;
    let mut command = false;
    let mut key = "";
    for part in spec.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => control = true,
            "alt" | "option" => option = true,
            "shift" => shift = true,
            "cmd" | "command" | "meta" => command = true,
            _ => key = part.trim(),
        }
    }
    let mut modifiers = Vec::new();
    if control {
        modifiers.push("⌃");
    }
    if option {
        modifiers.push("⌥");
    }
    if shift {
        modifiers.push("⇧");
    }
    if command {
        modifiers.push("⌘");
    }
    let key = if key.eq_ignore_ascii_case("space") {
        "Space"
    } else {
        key
    };
    modifiers.push(key);
    modifiers.join(" ")
}

#[cfg(windows)]
fn display_hotkey(spec: &str) -> String {
    spec.to_owned()
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn format_recorded_hotkey(modifiers: egui::Modifiers, key: egui::Key) -> Option<String> {
    let key_name = match key {
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::F10 => "F10",
        egui::Key::F11 => "F11",
        egui::Key::F12 => "F12",
        egui::Key::Space => "Space",
        egui::Key::Tab => "Tab",
        egui::Key::Insert => "Insert",
        egui::Key::Delete => "Delete",
        egui::Key::Home => "Home",
        egui::Key::End => "End",
        egui::Key::PageUp => "PageUp",
        egui::Key::PageDown => "PageDown",
        egui::Key::ArrowUp => "Up",
        egui::Key::ArrowDown => "Down",
        egui::Key::ArrowLeft => "Left",
        egui::Key::ArrowRight => "Right",
        _ => return None,
    };

    let mut parts: Vec<&str> = Vec::new();
    #[cfg(windows)]
    if modifiers.ctrl || modifiers.command {
        parts.push("Ctrl");
    }
    #[cfg(target_os = "macos")]
    {
        if modifiers.command {
            parts.push("Cmd");
        }
        if modifiers.ctrl {
            parts.push("Ctrl");
        }
    }
    if modifiers.alt {
        parts.push("Alt");
    }
    if modifiers.shift {
        parts.push("Shift");
    }
    #[cfg(target_os = "macos")]
    if parts.is_empty() {
        return None;
    }
    if parts.is_empty()
        && !matches!(
            key,
            egui::Key::F1
                | egui::Key::F2
                | egui::Key::F3
                | egui::Key::F4
                | egui::Key::F5
                | egui::Key::F6
                | egui::Key::F7
                | egui::Key::F8
                | egui::Key::F9
                | egui::Key::F10
                | egui::Key::F11
                | egui::Key::F12
        )
    {
        return None;
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn cursor_kind_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut CursorKind,
    groups: &[(String, Vec<CursorKind>)],
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    let current_source = groups
        .iter()
        .find(|(_, kinds)| kinds.contains(current))
        .map(|(name, _)| name.as_str())
        .unwrap_or("Filide Cursor");
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(cursor_kind_label(*current)).color(tokens.on_surface))
        .width(156.0)
        .show_ui(ui, |ui| {
            for (group_idx, (source_name, kinds)) in groups.iter().enumerate() {
                if group_idx > 0 {
                    ui.separator();
                }
                ui.label(
                    egui::RichText::new(source_name)
                        .size(10.5)
                        .color(tokens.on_surface_variant),
                );
                for &kind in kinds {
                    let selected = *current == kind;
                    let color = if selected {
                        tokens.primary
                    } else {
                        tokens.on_surface
                    };
                    if ui
                        .selectable_label(
                            selected,
                            egui::RichText::new(format!("  {}", cursor_kind_label(kind)))
                                .color(color),
                        )
                        .on_hover_text(format!("来源：{source_name}"))
                        .clicked()
                        && !selected
                    {
                        *current = kind;
                        changed = true;
                    }
                }
            }
        })
        .response
        .on_hover_text(format!("来源：{current_source}"));
    changed
}

pub(crate) fn curve_field(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    curve: &mut MotionCurve,
    tokens: Md3Tokens,
    plot: impl FnOnce(&mut egui::Ui, MotionCurve, Md3Tokens),
) -> bool {
    field_label(ui, label, tokens);
    ui.horizontal_wrapped(|ui| {
        let changed = curve_selector(ui, id_salt, curve, tokens);
        plot(ui, *curve, tokens);
        changed
    })
    .inner
}

pub(crate) fn curve_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut MotionCurve,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(curve_label(*current)).color(tokens.on_surface))
        .width(ui.available_width().min(176.0))
        .truncate()
        .show_ui(ui, |ui| {
            for curve in MotionCurve::ALL {
                let selected = *current == curve;
                let color = if selected {
                    tokens.primary
                } else {
                    tokens.on_surface
                };
                if ui
                    .selectable_label(
                        selected,
                        egui::RichText::new(curve_label(curve)).color(color),
                    )
                    .clicked()
                    && !selected
                {
                    *current = curve;
                    changed = true;
                }
            }
        });
    changed
}

pub(crate) fn button_anim_card(
    ui: &mut egui::Ui,
    slot_key: &str,
    title: &str,
    subtitle: &str,
    click_groups: &[(String, Vec<&cursor_core::MotionDef>)],
    config: &mut Config,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    md3_card(ui, tokens, |ui| {
        animation_header(ui, title, subtitle, tokens);
        let feedback = &mut config.click_feedback;
        let (action, curve, strength, default_action) = match slot_key {
            "click_middle" => (
                &mut feedback.middle,
                &mut feedback.middle_curve,
                &mut feedback.middle_strength,
                ButtonAction::Squeeze,
            ),
            "click_right" => (
                &mut feedback.right,
                &mut feedback.right_curve,
                &mut feedback.right_strength,
                ButtonAction::Secondary,
            ),
            _ => (
                &mut feedback.left,
                &mut feedback.left_curve,
                &mut feedback.left_strength,
                ButtonAction::Primary,
            ),
        };
        let motion_bindings = &mut config.motion_bindings;
        let mut enabled = *action != ButtonAction::None;
        if md3_switch_row(ui, "启用点击动画", "", &mut enabled, tokens) {
            *action = if enabled {
                default_action
            } else {
                ButtonAction::None
            };
            changed = true;
        }
        if !enabled {
            return;
        }
        ui.add_space(4.0);
        let mut selected_motion_id = motion_bindings
            .get(slot_key)
            .cloned()
            .filter(|id| {
                click_groups
                    .iter()
                    .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
            })
            .or_else(|| action.motion_id().map(str::to_owned));
        if render_grouped_motion_chips(
            ui,
            &format!("btn_action_chips_{slot_key}"),
            click_groups,
            &mut selected_motion_id,
            None,
            tokens,
        ) {
            if let Some(chosen_id) = selected_motion_id.as_deref() {
                motion_bindings.insert(slot_key.to_owned(), chosen_id.to_owned());
                if let Some(builtin_action) = button_action_for_motion_id(chosen_id) {
                    *action = builtin_action;
                } else if *action == ButtonAction::None {
                    *action = default_action;
                }
                changed = true;
            }
        }
        ui.add_space(6.0);
        if let Some(motion) = click_groups
            .iter()
            .flat_map(|(_, group)| group.iter().copied())
            .find(|m| {
                Some(m.id.as_str()) == selected_motion_id.as_deref()
                    && m.operator.is_none()
                    && (!m.channels.is_empty()
                        || !m.overlay_paths.is_empty()
                        || !m.emitters.is_empty())
            })
        {
            changed |= render_motion_params(ui, slot_key, motion, config, tokens);
            return;
        }
        changed |= curve_field(ui, "响应曲线", slot_key, curve, tokens, curve_preview);
        ui.add_space(6.0);
        field_label(ui, "强度", tokens);
        changed |= ui
            .add(egui::Slider::new(strength, 0.0..=2.0).suffix("×"))
            .changed();
    });
    changed
}

pub(crate) fn render_grouped_motion_chips(
    ui: &mut egui::Ui,
    id_prefix: &str,
    groups: &[(String, Vec<&cursor_core::MotionDef>)],
    selected_motion_id: &mut Option<String>,
    none_label: Option<&str>,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    if let Some(label) = none_label {
        let is_none = matches!(selected_motion_id.as_deref(), None | Some(""));
        ui.horizontal_wrapped(|ui| {
            if chip_button(ui, is_none, label, tokens).clicked() && !is_none {
                *selected_motion_id = None;
                changed = true;
            }
        });
        if !groups.is_empty() {
            ui.add_space(6.0);
        }
    }
    for (group_idx, (pack_source, motions)) in groups.iter().enumerate() {
        if group_idx > 0 {
            ui.add_space(6.0);
        }
        let items: Vec<(usize, &str)> = motions
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let label = if m.name.trim().is_empty() {
                    m.id.as_str()
                } else {
                    m.name.as_str()
                };
                (i, label)
            })
            .collect();
        let selected_idx = selected_motion_id
            .as_deref()
            .and_then(|id| motions.iter().position(|m| m.id == id));
        if let Some(clicked_idx) = dashed_collapsible_chip_box(
            ui,
            &format!("{id_prefix}_{pack_source}"),
            &items,
            selected_idx,
            pack_source,
            tokens,
        ) {
            let chosen = motions[clicked_idx];
            if selected_motion_id.as_deref() != Some(chosen.id.as_str()) {
                *selected_motion_id = Some(chosen.id.clone());
                changed = true;
            }
        }
    }
    changed
}

pub(crate) fn group_motions_by_source<'a>(
    registry: &'a MotionRegistry,
    event: MotionEventKind,
) -> Vec<(String, Vec<&'a cursor_core::MotionDef>)> {
    let mut groups: Vec<(String, Vec<&'a cursor_core::MotionDef>)> = Vec::new();
    for motion in registry.motions_for(event) {
        let source = registry
            .source_of(&motion.id)
            .unwrap_or("Fluctus Motion")
            .to_owned();
        if let Some((_, list)) = groups.iter_mut().find(|(name, _)| name == &source) {
            list.push(motion);
        } else {
            groups.push((source, vec![motion]));
        }
    }
    groups
}

pub(crate) fn motion_style_for_motion_id(id: &str) -> Option<MotionStyle> {
    match id {
        "anchored-drag" => Some(MotionStyle::AnchoredDrag),
        "elastic-bend" => Some(MotionStyle::ElasticBend),
        "glide-tilt" => Some(MotionStyle::GlideTilt),
        "follow-heading" => Some(MotionStyle::FollowHeading),
        _ => None,
    }
}

pub(crate) fn button_action_for_motion_id(id: &str) -> Option<ButtonAction> {
    match id {
        "primary-press" => Some(ButtonAction::Primary),
        "squeeze" => Some(ButtonAction::Squeeze),
        "secondary-wing" => Some(ButtonAction::Secondary),
        "rotate-tap" => Some(ButtonAction::RotateTap),
        _ => None,
    }
}

pub(crate) fn render_motion_params(
    ui: &mut egui::Ui,
    slot: &str,
    motion: &cursor_core::MotionDef,
    config: &mut Config,
    tokens: Md3Tokens,
) -> bool {
    let mut resolved = config.effective_motion_params(motion);
    let mut changed = false;
    let has_overrides = config.motion_param_overrides.contains_key(&motion.id);

    let mut current_group: Option<&str> = None;
    for param in &motion.params {
        let group = param
            .group
            .as_deref()
            .map(str::trim)
            .filter(|g| !g.is_empty());
        if group.is_some() && group != current_group {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(group.unwrap_or_default())
                    .size(12.0)
                    .family(semibold_family())
                    .color(tokens.primary),
            );
            current_group = group;
        }
        ui.add_space(6.0);
        let enabled = param.is_enabled(&resolved);
        let entry = resolved
            .entry(param.key.clone())
            .or_insert_with(|| param.default_value());
        changed |= render_param_schema_row(
            ui,
            &format!("{slot}_{}_{}", motion.id, param.key),
            param,
            entry,
            enabled,
            tokens,
        );
    }
    if !motion.params.is_empty() || !motion.presets.is_empty() {
        let mut reset_clicked = false;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if !motion.presets.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for preset in &motion.presets {
                        if chip_button(ui, false, &preset.name, tokens).clicked() {
                            for (k, v) in &preset.values {
                                resolved.insert(k.clone(), v.clone());
                            }
                            changed = true;
                        }
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(has_overrides, |ui| {
                    if chip_button(ui, false, "恢复默认", tokens)
                        .on_hover_text("仅重置当前动效的参数")
                        .clicked()
                    {
                        reset_clicked = true;
                    }
                });
            });
        });
        if reset_clicked {
            config.motion_param_overrides.remove(&motion.id);
            return true;
        }
    }
    if changed {
        config
            .motion_param_overrides
            .insert(motion.id.clone(), resolved);
    }
    changed
}

pub(crate) fn render_param_schema_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    schema: &cursor_core::ParamSchema,
    value: &mut cursor_core::ParamValue,
    enabled: bool,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| match (&schema.kind, value) {
        (
            cursor_core::ParamKind::Float {
                min,
                max,
                step,
                unit,
                ..
            },
            cursor_core::ParamValue::Float(v),
        ) => {
            field_label(ui, &schema.label, tokens);
            let mut slider = egui::Slider::new(v, *min..=*max);
            if let Some(s) = step {
                slider = slider.step_by(*s as f64);
            }
            if let Some(u) = unit {
                slider = slider.suffix(u.as_str());
            }
            if ui.add(slider).changed() {
                changed = true;
            }
        }
        (cursor_core::ParamKind::Bool { .. }, cursor_core::ParamValue::Bool(b)) => {
            if md3_switch_row(ui, &schema.label, "", b, tokens) {
                changed = true;
            }
        }
        (cursor_core::ParamKind::Enum { options, .. }, cursor_core::ParamValue::Enum(selected)) => {
            field_label(ui, &schema.label, tokens);
            let current_label = options
                .iter()
                .find(|o| o.value == *selected)
                .map_or(selected.as_str(), |o| o.label.as_str());
            egui::ComboBox::from_id_salt(id_salt)
                .selected_text(current_label)
                .truncate()
                .show_ui(ui, |ui| {
                    for opt in options {
                        if ui
                            .selectable_value(selected, opt.value.clone(), &opt.label)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        }
        (cursor_core::ParamKind::Curve { .. }, cursor_core::ParamValue::Curve(curve)) => {
            changed |= curve_field(ui, &schema.label, id_salt, curve, tokens, curve_preview);
        }
        _ => {}
    });
    changed
}

pub(crate) fn dashed_collapsible_chip_box<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[(T, &str)],
    selected: Option<T>,
    source_label: &str,
    tokens: Md3Tokens,
) -> Option<T> {
    dashed_collapsible_chip_box_labeled(
        ui,
        id_salt,
        items,
        selected,
        &format!("来源：{source_label}"),
        tokens,
    )
}

pub(crate) fn dashed_collapsible_chip_box_labeled<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[(T, &str)],
    selected: Option<T>,
    corner_label: &str,
    tokens: Md3Tokens,
) -> Option<T> {
    let mut clicked_item = None;
    let expand_id = egui::Id::new(id_salt).with("expanded");
    let mut expanded = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(expand_id))
        .unwrap_or(false);

    let outer_margin = 10.0_f32;
    let bottom_label_space = if corner_label.is_empty() {
        0.0_f32
    } else {
        16.0_f32
    };
    let available_w = (ui.available_width() - outer_margin * 2.0).max(80.0);
    let item_gap = ui.spacing().item_spacing.x;
    let chip_font = egui::FontId::proportional(12.5);
    let btn_pad_x = ui.spacing().button_padding.x * 2.0 + 4.0;

    let measure_chip = |ui: &egui::Ui, label: &str| -> f32 {
        ui.painter()
            .layout_no_wrap(label.to_owned(), chip_font.clone(), tokens.on_surface)
            .size()
            .x
            + btn_pad_x
    };

    // Pass 1: check whether all items fit within 2 rows.
    let mut overflows = false;
    let mut row = 0usize;
    let mut row_x = 0.0_f32;
    for (_, label) in items {
        let chip_w = measure_chip(ui, label);
        let next_x = if row_x == 0.0 {
            chip_w
        } else {
            row_x + item_gap + chip_w
        };
        if row_x > 0.0 && next_x > available_w {
            row += 1;
            row_x = chip_w;
        } else {
            row_x = next_x;
        }
        if row >= 2 {
            overflows = true;
            break;
        }
    }

    // Pass 2: if overflowing and collapsed, pack items into 2 rows leaving exact room on row 2 for the toggle button.
    let visible_count = if overflows && !expanded {
        let toggle_sample = format!("+ 展开 ({})", items.len());
        let toggle_w = measure_chip(ui, &toggle_sample) + 6.0;
        let mut r = 0usize;
        let mut rx = 0.0_f32;
        let mut count = 0usize;
        for (_, label) in items {
            let chip_w = measure_chip(ui, label);
            let next_x = if rx == 0.0 {
                chip_w
            } else {
                rx + item_gap + chip_w
            };
            if rx > 0.0 && next_x > available_w {
                r += 1;
                rx = chip_w;
            } else {
                rx = next_x;
            }
            if r >= 2 {
                break;
            }
            if r == 1 && rx + item_gap + toggle_w > available_w {
                break;
            }
            count += 1;
        }
        count
    } else {
        items.len()
    };

    let response = egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: outer_margin as i8,
            right: outer_margin as i8,
            top: outer_margin as i8,
            bottom: (outer_margin + bottom_label_space) as i8,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for &(value, label) in items.iter().take(visible_count) {
                    if chip_button(ui, selected == Some(value), label, tokens).clicked() {
                        clicked_item = Some(value);
                    }
                }
                if overflows {
                    let toggle_text = if expanded {
                        "− 收起".to_owned()
                    } else {
                        format!("+ 展开 ({})", items.len() - visible_count)
                    };
                    let toggle_resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(toggle_text)
                                .size(12.0)
                                .color(tokens.primary),
                        )
                        .fill(tokens.primary.linear_multiply(0.10))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            tokens.primary.linear_multiply(0.45),
                        ))
                        .corner_radius(CornerRadius::same(16)),
                    );
                    if toggle_resp.clicked() {
                        expanded = !expanded;
                        ui.ctx().data_mut(|d| d.insert_temp(expand_id, expanded));
                        ui.ctx().request_repaint();
                    }
                }
            });
        });

    // Draw a continuous rounded-rectangle dashed outline.
    let rect = response.response.rect;
    let r = 10.0_f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut pts = Vec::with_capacity(32);
    let arc_steps = 6usize;
    let corners = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0_f32,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0_f32,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
    ];
    for (center, start_a, end_a) in corners {
        for i in 0..=arc_steps {
            let t = i as f32 / arc_steps as f32;
            let a = start_a + (end_a - start_a) * t;
            pts.push(egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r));
        }
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    let stroke = egui::Stroke::new(1.0_f32, tokens.outline_variant);
    let painter = ui.painter();
    painter.add(egui::Shape::dashed_line(&pts, stroke, 5.0_f32, 4.0_f32));

    // Draw corner label tucked into the bottom-right corner when non-empty.
    if !corner_label.is_empty() {
        let galley = painter.layout_no_wrap(
            corner_label.to_owned(),
            egui::FontId::proportional(10.5),
            tokens.on_surface_variant,
        );
        let badge_pos = egui::pos2(
            rect.right() - outer_margin - galley.size().x,
            rect.bottom() - galley.size().y - 4.0,
        );
        painter.galley(badge_pos, galley, tokens.on_surface_variant);
    }

    clicked_item
}

pub(crate) fn pack_chip_button(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    colors: crate::md3_theme::PackBadgeColors,
) -> egui::Response {
    let (fill, text_color, stroke) = if selected {
        (
            colors.bg_active,
            colors.fg_active,
            Stroke::new(1.0_f32, colors.bg_active),
        )
    } else {
        (colors.bg, colors.fg, Stroke::new(1.0_f32, colors.border))
    };
    let text = if selected {
        egui::RichText::new(label)
            .size(12.0)
            .family(semibold_family())
            .color(text_color)
    } else {
        egui::RichText::new(label).size(12.0).color(text_color)
    };
    let button = egui::Button::new(text)
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(16))
        .min_size(egui::vec2(0.0, 28.0));
    ui.add(button)
}

/// Inline notice box used for compatibility warnings and hints. `severity` picks the
/// error (warning) or neutral (hint) styling; the red-bordered warning matches the
/// remote-control compatibility notice so important warnings look the same everywhere.
/// `Hint` is only constructed inside the Windows-only performance page, so the enum
/// must stay referenced on every platform to avoid dead-code warnings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeSeverity {
    Warning,
    Hint,
}

pub(crate) fn notice_box(
    ui: &mut egui::Ui,
    text: &str,
    severity: NoticeSeverity,
    tokens: Md3Tokens,
) {
    let (stroke_color, text_color) = match severity {
        NoticeSeverity::Warning => (tokens.error, tokens.error),
        NoticeSeverity::Hint => (tokens.outline_variant, tokens.on_surface_variant),
    };
    egui::Frame::new()
        .fill(tokens.surface_container_high)
        .stroke(Stroke::new(1.0_f32, stroke_color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).color(text_color)).wrap());
        });
}

pub(crate) struct MultiChipItem<'a> {
    pub label: &'a str,
    pub selected: bool,
    pub enabled: bool,
    pub disabled_hint: Option<String>,
}

/// Dashed rounded-rectangle box with 2-row overflow collapse for multi-select toggle chips.
/// Returns `(clicked_index, right_clicked_index)`.
pub(crate) fn dashed_collapsible_multi_chip_box(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[MultiChipItem<'_>],
    corner_label: &str,
    tokens: Md3Tokens,
) -> (Option<usize>, Option<usize>) {
    let mut clicked_idx = None;
    let mut right_clicked_idx = None;
    let expand_id = egui::Id::new(id_salt).with("expanded");
    let mut expanded = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(expand_id))
        .unwrap_or(false);

    let outer_margin = 10.0_f32;
    let bottom_label_space = if corner_label.is_empty() {
        0.0_f32
    } else {
        11.0_f32
    };
    let h_spacing = 6.0_f32;
    let v_spacing = 6.0_f32;
    let pad_x = 8.0_f32;
    let content_max_w = (ui.available_width() - outer_margin * 2.0).max(80.0_f32);
    let font_id = egui::FontId::proportional(12.5);
    let measure_w = |text: &str| -> f32 {
        ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id.clone(), egui::Color32::WHITE))
            .size()
            .x
            + pad_x * 2.0
            + 2.0
    };
    let toggle_label = if expanded { "收起" } else { "展开全部" };
    let toggle_w = measure_w(toggle_label);

    let item_widths: Vec<f32> = items.iter().map(|it| measure_w(it.label)).collect();
    let mut row = 0usize;
    let mut x = 0.0_f32;
    let mut overflows = false;
    for &w in &item_widths {
        let needed = if x > 0.0 { h_spacing + w } else { w };
        if x > 0.0 && x + needed > content_max_w {
            row += 1;
            x = w;
        } else {
            x += needed;
        }
        if row >= 2 {
            overflows = true;
            break;
        }
    }

    let visible_count = if overflows && !expanded {
        let mut r = 0usize;
        let mut rx = 0.0_f32;
        let mut count = 0usize;
        for &w in &item_widths {
            let needed = if rx > 0.0 { h_spacing + w } else { w };
            let next_x = if rx > 0.0 && rx + needed > content_max_w {
                r += 1;
                w
            } else {
                rx + needed
            };
            if r > 1 {
                break;
            }
            if r == 1 && next_x + h_spacing + toggle_w > content_max_w {
                break;
            }
            rx = next_x;
            count += 1;
        }
        count
    } else {
        items.len()
    };

    let response = egui::Frame::new()
        .fill(egui::Color32::TRANSPARENT)
        .inner_margin(egui::Margin {
            left: outer_margin as i8,
            right: outer_margin as i8,
            top: outer_margin as i8,
            bottom: (outer_margin + bottom_label_space) as i8,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(h_spacing, v_spacing);
            ui.horizontal_wrapped(|ui| {
                for (idx, item) in items.iter().enumerate().take(visible_count) {
                    let resp = chip_button_enabled(
                        ui,
                        item.selected,
                        item.enabled,
                        item.label,
                        tokens,
                    );
                    let resp = if let Some(hint) = &item.disabled_hint {
                        resp.on_disabled_hover_text(hint.clone())
                    } else {
                        resp
                    };
                    if resp.clicked() {
                        clicked_idx = Some(idx);
                    }
                    if resp.secondary_clicked() {
                        right_clicked_idx = Some(idx);
                    }
                }
                if overflows {
                    let label = if expanded {
                        "收起".to_owned()
                    } else {
                        format!("展开全部 (+{})", items.len().saturating_sub(visible_count))
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(11.5)
                            .color(tokens.primary),
                    )
                    .fill(tokens.primary_container.linear_multiply(0.55))
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(14));
                    if ui.add(btn).clicked() {
                        expanded = !expanded;
                        ui.ctx().data_mut(|d| d.insert_temp(expand_id, expanded));
                    }
                }
            });
        });

    let rect = response.response.rect;
    let stroke = Stroke::new(1.0_f32, tokens.outline_variant);
    let r = 10.0_f32;
    let painter = ui.painter();
    let label_galley = if corner_label.is_empty() {
        None
    } else {
        Some(painter.layout_no_wrap(
            corner_label.to_owned(),
            egui::FontId::proportional(10.5),
            tokens.on_surface_variant,
        ))
    };
    let mut pts = Vec::new();
    let push_arc = |out: &mut Vec<egui::Pos2>,
                    center: egui::Pos2,
                    start_deg: f32,
                    end_deg: f32| {
        let steps = 5;
        for i in 0..=steps {
            let a = (start_deg + (end_deg - start_deg) * (i as f32 / steps as f32)).to_radians();
            out.push(egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r));
        }
    };
    push_arc(&mut pts, egui::pos2(rect.left() + r, rect.top() + r), 180.0, 270.0);
    push_arc(&mut pts, egui::pos2(rect.right() - r, rect.top() + r), 270.0, 360.0);
    push_arc(&mut pts, egui::pos2(rect.right() - r, rect.bottom() - r), 0.0, 90.0);
    push_arc(&mut pts, egui::pos2(rect.left() + r, rect.bottom() - r), 90.0, 180.0);
    if let Some(first) = pts.first().copied() {
        pts.push(first);
    }
    painter.add(egui::Shape::dashed_line(&pts, stroke, 5.0_f32, 4.0_f32));
    if let Some(galley) = label_galley {
        let lx = rect.right() - galley.size().x - 10.0;
        let ly = rect.bottom() - galley.size().y - 4.0;
        let bg_rect = egui::Rect::from_min_size(
            egui::pos2(lx - 3.0, ly - 1.0),
            galley.size() + egui::vec2(6.0, 2.0),
        );
        painter.rect_filled(bg_rect, 2.0, tokens.surface_container_low);
        painter.galley(egui::pos2(lx, ly), galley, tokens.on_surface_variant);
    }
    (clicked_idx, right_clicked_idx)
}
