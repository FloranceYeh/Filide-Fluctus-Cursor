use cursor_platform_win::shell_guard::BUILTIN_PROTECTED_SHELL_CLASSES;
use eframe::egui::{self};

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{chip_button, hotkey_row, section_caption};
use crate::{elevate_request_signal_path, HotkeySlot, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_windows_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "全屏游戏/视频自动避让",
                "检测到全屏窗口时自动恢复原生光标",
                &mut self.config.yield_on_fullscreen,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                "管理员窗口避让 (UIPI)",
                "在高权限窗口上方自动切回静态备用光标",
                &mut self.config.yield_on_elevated,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                section_caption(ui, "原生回退窗口类名", tokens);
                let has_overrides = !self.config.extra_protected_shell_classes.is_empty()
                    || !self.config.disabled_protected_shell_classes.is_empty();
                if has_overrides {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chip_button(ui, false, "恢复默认", tokens).clicked() {
                            self.config.extra_protected_shell_classes.clear();
                            self.config.disabled_protected_shell_classes.clear();
                            self.dirty = true;
                        }
                    });
                }
            });
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "指针位于以下类名窗口上方时自动切回原生光标，避免被系统 XAML 弹出层遮挡（可用 Spy++ / AHK 查看类名）。",
                    )
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let input_h = 34.0;
                let btn_w = 68.0;
                let input_w =
                    (ui.available_width() - btn_w - ui.spacing().item_spacing.x).max(160.0);
                let resp = ui
                    .scope(|ui| {
                        ui.style_mut().visuals.widgets.inactive.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.hovered.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.active.corner_radius =
                            egui::CornerRadius::same(10);
                        let edit = egui::TextEdit::singleline(&mut self.shell_class_input)
                            .hint_text("输入窗口类名，如 MyPopupClass")
                            .margin(egui::vec2(10.0, 7.0))
                            .desired_width(input_w);
                        ui.add_sized([input_w, input_h], edit)
                    })
                    .inner;
                let pressed_enter =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add_btn = ui.add_sized(
                    [btn_w, input_h],
                    egui::Button::new("添加").corner_radius(egui::CornerRadius::same(10)),
                );
                if (add_btn.clicked() || pressed_enter) && !self.shell_class_input.trim().is_empty()
                {
                    let cls = self.shell_class_input.trim().to_owned();
                    let before_disabled = self.config.disabled_protected_shell_classes.len();
                    self.config
                        .disabled_protected_shell_classes
                        .retain(|c| c != &cls);
                    if self.config.disabled_protected_shell_classes.len() != before_disabled {
                        self.dirty = true;
                    }
                    if !BUILTIN_PROTECTED_SHELL_CLASSES.contains(&cls.as_str())
                        && !self.config.extra_protected_shell_classes.contains(&cls)
                    {
                        self.config.extra_protected_shell_classes.push(cls);
                        self.dirty = true;
                    }
                    self.shell_class_input.clear();
                }
            });

            if !self.config.extra_protected_shell_classes.is_empty() {
                ui.add_space(6.0);
                let mut remove_idx: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (idx, cls) in self.config.extra_protected_shell_classes.iter().enumerate() {
                        let label = egui::RichText::new(format!("{cls}  ×"))
                            .size(11.5)
                            .color(tokens.on_surface);
                        if ui
                            .selectable_label(true, label)
                            .on_hover_text("移除自定义类名")
                            .clicked()
                        {
                            remove_idx = Some(idx);
                        }
                    }
                });
                if let Some(idx) = remove_idx {
                    self.config.extra_protected_shell_classes.remove(idx);
                    self.dirty = true;
                }
            }

            ui.add_space(4.0);
            egui::CollapsingHeader::new(format!(
                "内置默认类名 ({})",
                BUILTIN_PROTECTED_SHELL_CLASSES.len()
            ))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("点击切换启用状态；灰显表示强制保留动态光标。")
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for &cls in BUILTIN_PROTECTED_SHELL_CLASSES {
                        let disabled = self
                            .config
                            .disabled_protected_shell_classes
                            .iter()
                            .any(|c| c == cls);
                        let label = egui::RichText::new(cls).size(11.5).color(if disabled {
                            tokens.on_surface_variant
                        } else {
                            tokens.on_surface
                        });
                        if ui.selectable_label(!disabled, label).clicked() {
                            if disabled {
                                self.config
                                    .disabled_protected_shell_classes
                                    .retain(|c| c != cls);
                            } else {
                                self.config
                                    .disabled_protected_shell_classes
                                    .push(cls.to_owned());
                            }
                            self.dirty = true;
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "系统集成", tokens);
            if md3_switch_row(
                ui,
                "开机时启动",
                "登录 Windows 后自动启动 Filide Fluctus Cursor",
                &mut self.config.launch_on_startup,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "关联 .ffcpack 文件（用 Filide Fluctus Cursor 打开）",
                "双击 .ffcpack 光标包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffcpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "关联 .ffmpack 文件（用 Filide Fluctus Cursor 打开）",
                "双击 .ffmpack 动效包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffmpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "截图 / 录屏时隐藏光标",
                "通过系统捕获排除属性（WDA_EXCLUDEFROMCAPTURE，需 Win10 2004+）让截图和录屏不拍到动态光标",
                &mut self.config.exclude_from_capture,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "路径级光标反色",
                "对光标包中标注了 invert 的路径（如文本 I 型、十字准星）按背景像素实时反色",
                &mut self.config.invert_cursor_paths,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            let mut hide_tray = self.config.hide_tray_icon;
            if md3_switch_row(
                ui,
                "隐藏系统托盘图标",
                "隐藏右下角托盘图标但保持后台运行；建议先在下方设置一键打开设置快捷键",
                &mut hide_tray,
                tokens,
            ) {
                if hide_tray && !self.config.hide_tray_icon {
                    self.hide_tray_alert_open = true;
                } else {
                    self.config.hide_tray_icon = hide_tray;
                    self.dirty = true;
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "全局快捷键", tokens);
            hotkey_row(
                ui,
                "打开设置界面 (GUI)",
                "一键打开或唤起设置窗口（隐藏托盘图标时建议设置）",
                HotkeySlot::OpenGui,
                &mut self.config.hotkeys.open_gui,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                "暂停 / 恢复动画",
                "全局切换动态覆盖层显示状态",
                HotkeySlot::TogglePause,
                &mut self.config.hotkeys.toggle_pause,
                "Ctrl+Alt+M",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                "抓拍当前光标指纹",
                "将鼠标悬停处的系统光标轮廓直接保存到指纹映射列表",
                HotkeySlot::CaptureFingerprint,
                &mut self.config.hotkeys.capture_fingerprint,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                "切换截图 / 录屏隐藏",
                "全局切换动态光标在截图和录屏中的显示状态（默认未绑定）",
                HotkeySlot::ToggleExcludeFromCapture,
                &mut self.config.hotkeys.toggle_exclude_from_capture,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            let all_hotkeys = [
                self.config.hotkeys.open_gui.trim(),
                self.config.hotkeys.toggle_pause.trim(),
                self.config.hotkeys.capture_fingerprint.trim(),
                self.config.hotkeys.toggle_exclude_from_capture.trim(),
            ];
            let has_conflict = (0..all_hotkeys.len()).any(|i| {
                !all_hotkeys[i].is_empty()
                    && ((i + 1)..all_hotkeys.len())
                        .any(|j| all_hotkeys[i].eq_ignore_ascii_case(all_hotkeys[j]))
            });
            if has_conflict {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("不同操作不能使用相同快捷键，请修改其中重复项。")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(217, 65, 65)),
                );
            } else {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "点击按钮后按下组合键即可录制（Esc 取消）；支持 Ctrl / Alt / Shift + 字母 / 数字 / F1–F12。",
                        )
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "权限", tokens);
            let is_elevated = cursor_platform_win::elevation::is_current_process_elevated();
            let mut elevate_checked = is_elevated;
            let elevate_subtitle = if is_elevated {
                "当前已处于管理员权限；如需切回普通权限，请退出后重新启动"
            } else {
                "开启后将弹出 UAC 请求提权重启，可覆盖任务管理器等管理员窗口"
            };
            if md3_switch_row(
                ui,
                "以管理员权限运行",
                elevate_subtitle,
                &mut elevate_checked,
                tokens,
            ) {
                if !is_elevated && elevate_checked {
                    let signal = elevate_request_signal_path(&self.config_path);
                    match std::fs::write(&signal, "1") {
                        Ok(()) => {
                            self.status_text = "正在请求管理员权限重启…".to_owned();
                        }
                        Err(err) => {
                            self.status_text = format!("提权请求写入失败：{err}");
                        }
                    }
                } else if is_elevated {
                    self.status_text =
                        "当前已处于管理员权限；如需切回普通权限，请从托盘退出后重新启动".to_owned();
                }
            }
        });
    }
}
