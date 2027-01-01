use cursor_core::RemoteControlCompat;
use cursor_platform_win::shell_guard::BUILTIN_PROTECTED_SHELL_CLASSES;
use eframe::egui::{self};

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    chip_button, field_label, hotkey_row, notice_box, section_caption, NoticeSeverity,
};
use crate::{elevate_request_signal_path, HotkeySlot, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_windows_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::tr(self.config.language, "避让", "Yield & Exclusion"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "全屏游戏/视频自动避让",
                    "Auto-yield on Fullscreen Games/Video",
                ),
                "检测到全屏窗口时自动恢复原生光标",
                &mut self.config.yield_on_fullscreen,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "管理员窗口避让 (UIPI)",
                    "Yield on Elevated Windows (UIPI)",
                ),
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
                section_caption(ui, "原生回退窗口类名", "", tokens);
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
            section_caption(
                ui,
                crate::i18n::tr(self.config.language, "系统集成", "System Integration"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::tr(self.config.language, "开机时启动", "Launch on Startup"),
                "登录 Windows 后自动启动 Filide Fluctus Cursor",
                &mut self.config.launch_on_startup,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "关联 .ffcpack 文件（用 Filide Fluctus Cursor 打开）",
                    "Associate .ffcpack files with Filide Fluctus Cursor",
                ),
                "双击 .ffcpack 光标包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffcpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "关联 .ffmpack 文件（用 Filide Fluctus Cursor 打开）",
                    "Associate .ffmpack files with Filide Fluctus Cursor",
                ),
                "双击 .ffmpack 动效包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffmpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "关联 .ffapack 文件（用 Filide Fluctus Cursor 打开）",
                    "Associate .ffapack files with Filide Fluctus Cursor",
                ),
                "双击 .ffapack 挂件包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffapack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::tr(self.config.language, "截图 / 录屏时隐藏光标", "Hide Cursor in Screenshots / Recordings"),
                "通过系统捕获排除属性（WDA_EXCLUDEFROMCAPTURE，需 Win10 2004+）让截图和录屏不拍到动态光标；会同时作用于所有基于系统捕获的画面（含 Sunshine、UU远程、ToDesk、会议共享等）",
                &mut self.config.exclude_from_capture,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            field_label(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "远程控制自动兼容",
                    "Remote Control Compatibility",
                ),
                tokens,
            );
            let current_compat = self.config.resolved_remote_control_compat();
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    (RemoteControlCompat::AllowCapture, "放行捕获（推荐）"),
                    (RemoteControlCompat::StaticCursor, "切回静态光标"),
                    (RemoteControlCompat::Off, "关闭"),
                ] {
                    if chip_button(ui, current_compat == mode, label, tokens).clicked()
                        && (current_compat != mode
                            || self.config.remote_control_compat != Some(mode))
                    {
                        self.config.remote_control_compat = Some(mode);
                        self.dirty = true;
                    }
                }
            });
            ui.add_space(4.0);
            let compat_hint = match current_compat {
                RemoteControlCompat::AllowCapture => {
                    "检测到远程桌面 (RDP) 或持续注入式鼠标移动（如 Sunshine、UU远程、ToDesk、向日葵、RustDesk、Parsec）时，自动临时放行捕获让远端可见动态光标；回到本机移动物理鼠标后自动恢复。注意：非 RDP 场景为启发式识别，若本机鼠标宏或自动化脚本持续模拟移动光标也可能短暂触发（纯连点与触控/手写笔已过滤）。"
                }
                RemoteControlCompat::StaticCursor => {
                    "检测到远程桌面 (RDP) 或持续注入式鼠标移动时，自动切回可见静态光标，便于远端客户端本地低延迟绘制指针；回到本机移动物理鼠标后自动恢复。注意：非 RDP 场景为启发式识别，持续模拟鼠标移动的本地宏也可能短暂触发。"
                }
                RemoteControlCompat::Off => {
                    "不对远程控制或远程桌面会话做自动兼容处理，严格遵循上方「截图 / 录屏时隐藏光标」开关。"
                }
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(compat_hint)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            if self.config.hide_native_cursor && self.config.exclude_from_capture {
                ui.add_space(6.0);
                let is_off = current_compat == RemoteControlCompat::Off;
                let (severity, notice) = if is_off {
                    (
                        NoticeSeverity::Warning,
                        "兼容性警告：当前已隐藏系统原生光标且关闭了远程自动兼容，开启此项后 Sunshine、UU远程、ToDesk、会议共享等画面中将完全看不到光标。可通过系统托盘右键菜单或下方快捷键随时切换。",
                    )
                } else {
                    (
                        NoticeSeverity::Hint,
                        "提示：纯画面共享（如 OBS、会议共享且无远程操控）或部分远程软件的驱动级游戏鼠标模式不会触发自动兼容，此时可通过系统托盘右键菜单或下方快捷键快速切换。",
                    )
                };
                notice_box(ui, notice, severity, tokens);
            }
            ui.add_space(4.0);
            let mut hide_tray = self.config.hide_tray_icon;
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "隐藏系统托盘图标",
                    "Hide System Tray Icon",
                ),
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
            section_caption(ui, "全局快捷键", "", tokens);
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
            section_caption(
                ui,
                crate::i18n::tr(self.config.language, "权限", "Permissions"),
                "",
                tokens,
            );
            let is_elevated = cursor_platform_win::elevation::is_current_process_elevated();
            let mut elevate_checked = is_elevated;
            let elevate_subtitle = if is_elevated {
                "当前已处于管理员权限；如需切回普通权限，请退出后重新启动"
            } else {
                "开启后将弹出 UAC 请求提权重启，可覆盖任务管理器等管理员窗口"
            };
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "以管理员权限运行",
                    "Run as Administrator",
                ),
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
