//! Bluetooth Audio & Windows A2DP HD Codec Driver settings page.

use openhid_bt_audio::{
    WindowsDriverStatus, check_driver_status, install_or_update_driver, is_driver_setup_applicable,
    probe_codec_libraries, uninstall_driver,
};

use super::{
    ActiveTheme, Axis, Button, ButtonVariants, Context, Disableable, Entity, IconName,
    ParentElement, SettingField, SettingGroup, SettingItem, SettingPage, SettingsView, Sizable,
    Styled, Tag, div, h_flex, theme, v_flex,
};
use crate::ui::theme::Typography as _;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DriverActionKind {
    Install,
    Uninstall,
}

#[derive(Default)]
pub(super) enum BtDriverOp {
    #[default]
    Idle,
    Running(DriverActionKind),
    Finished {
        action: DriverActionKind,
        result: Result<(), String>,
    },
}

impl SettingsView {
    fn run_bt_driver_install(&mut self, cx: &mut Context<Self>) {
        if matches!(self.bt_driver_op, BtDriverOp::Running(_)) {
            return;
        }
        self.bt_driver_op = BtDriverOp::Running(DriverActionKind::Install);
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let outcome = bg
                .spawn(async { install_or_update_driver().map_err(|e| e.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.bt_driver_op = BtDriverOp::Finished {
                    action: DriverActionKind::Install,
                    result: outcome,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn run_bt_driver_uninstall(&mut self, cx: &mut Context<Self>) {
        if matches!(self.bt_driver_op, BtDriverOp::Running(_)) {
            return;
        }
        self.bt_driver_op = BtDriverOp::Running(DriverActionKind::Uninstall);
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let outcome = bg
                .spawn(async { uninstall_driver().map_err(|e| e.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.bt_driver_op = BtDriverOp::Finished {
                    action: DriverActionKind::Uninstall,
                    result: outcome,
                };
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) fn bluetooth_page(view: Entity<SettingsView>) -> SettingPage {
    let mut page = SettingPage::new("Bluetooth Audio")
        .icon(IconName::Settings2)
        .default_open(true);

    if is_driver_setup_applicable() {
        page = page.group(windows_driver_group(view));
    } else {
        page = page.group(
            SettingGroup::new()
                .title("Bluetooth Audio Stack")
                .item(
                    SettingItem::new(
                        "Native OS Driver Active",
                        SettingField::render(|_options, _window, _cx| {
                            Tag::success().child("Native BlueZ / PipeWire")
                        }),
                    )
                    .description(
                        "Linux and macOS handle A2DP codecs natively — no custom Windows A2DP driver setup is needed.",
                    ),
                ),
        );
    }

    page.group(codec_encoders_group())
}

fn windows_driver_group(view: Entity<SettingsView>) -> SettingGroup {
    let driver = check_driver_status();
    let (status_label, primary_btn_label) = match driver.status {
        WindowsDriverStatus::NotInstalled => ("Not Installed", "Install Driver"),
        WindowsDriverStatus::Installed => ("Installed", "Reinstall / Repair"),
        WindowsDriverStatus::UpdateAvailable => ("Update Available", "Update Driver"),
        WindowsDriverStatus::NotApplicable => ("Native OS Stack", "Install"),
    };

    let installed_desc = match driver.installed_version {
        Some(ref v) => format!(
            "OpenHID/BT Windows A2DP HD Audio Driver v{v} (bundled v{}). Enables LDAC, aptX HD, aptX Adaptive, aptX LL, and SBC XQ on Windows.",
            driver.bundled_version
        ),
        None => format!(
            "Stock Windows BthA2dp.sys is active (no LDAC / aptX HD). Install OpenHID/BT A2DP Driver v{} for Linux/Android-grade codecs.",
            driver.bundled_version
        ),
    };

    let can_uninstall = matches!(
        driver.status,
        WindowsDriverStatus::Installed | WindowsDriverStatus::UpdateAvailable
    );
    let status = driver.status;

    SettingGroup::new()
        .title("Windows Bluetooth A2DP Driver")
        .description("Replaces stock BthA2dp.sys with open-source LDAC and aptX codec encoders.")
        .item(
            SettingItem::new(
                "Driver Status",
                SettingField::render(move |_options, _window, cx| {
                    driver_status_field(
                        &view,
                        status,
                        status_label,
                        primary_btn_label,
                        can_uninstall,
                        cx,
                    )
                }),
            )
            .layout(Axis::Vertical)
            .description(installed_desc),
        )
}

fn driver_status_field(
    view: &Entity<SettingsView>,
    status: WindowsDriverStatus,
    status_label: &'static str,
    primary_btn_label: &'static str,
    can_uninstall: bool,
    cx: &super::App,
) -> gpui::Div {
    let pal = theme::palette(cx);
    let op = &view.read(cx).bt_driver_op;
    let running_kind = match op {
        BtDriverOp::Running(kind) => Some(*kind),
        _ => None,
    };
    let is_running = running_kind.is_some();

    let tag = match status {
        WindowsDriverStatus::Installed => Tag::success().child(status_label),
        WindowsDriverStatus::UpdateAvailable => Tag::warning().child(status_label),
        _ => Tag::secondary().child(status_label),
    };

    let install_label = if running_kind == Some(DriverActionKind::Install) {
        "Installing…"
    } else {
        primary_btn_label
    };
    let uninstall_label = if running_kind == Some(DriverActionKind::Uninstall) {
        "Restoring…"
    } else {
        "Restore Windows Default"
    };

    let mut actions = h_flex().gap_2().items_center().child(tag).child(
        Button::new("bt-driver-install")
            .small()
            .primary()
            .disabled(is_running)
            .label(install_label)
            .on_click({
                let view = view.clone();
                move |_, _, cx| {
                    view.update(cx, SettingsView::run_bt_driver_install);
                }
            }),
    );
    if can_uninstall {
        actions = actions.child(
            Button::new("bt-driver-uninstall")
                .small()
                .disabled(is_running)
                .label(uninstall_label)
                .on_click({
                    let view = view.clone();
                    move |_, _, cx| {
                        view.update(cx, SettingsView::run_bt_driver_uninstall);
                    }
                }),
        );
    }

    let feedback = match op {
        BtDriverOp::Idle => None,
        BtDriverOp::Running(DriverActionKind::Install) => Some((
            pal.text_muted,
            "Waiting for administrator approval (UAC) and installing driver…".to_string(),
        )),
        BtDriverOp::Running(DriverActionKind::Uninstall) => Some((
            pal.text_muted,
            "Waiting for administrator approval (UAC) and restoring default Windows driver…"
                .to_string(),
        )),
        BtDriverOp::Finished {
            action: DriverActionKind::Install,
            result: Ok(()),
        } => Some((
            cx.theme().success,
            "Driver installed successfully. Reconnect your Bluetooth headset if it is currently active."
                .to_string(),
        )),
        BtDriverOp::Finished {
            action: DriverActionKind::Uninstall,
            result: Ok(()),
        } => Some((
            cx.theme().success,
            "Default Windows Bluetooth A2DP driver restored.".to_string(),
        )),
        BtDriverOp::Finished {
            action: DriverActionKind::Install,
            result: Err(err),
        } => Some((
            cx.theme().danger,
            format!("Driver installation failed: {err}"),
        )),
        BtDriverOp::Finished {
            action: DriverActionKind::Uninstall,
            result: Err(err),
        } => Some((
            cx.theme().danger,
            format!("Driver restore failed: {err}"),
        )),
    };

    v_flex().w_full().gap_2().child(actions).children(
        feedback.map(|(color, msg)| div().w_full().text_caption().text_color(color).child(msg)),
    )
}

fn codec_encoders_group() -> SettingGroup {
    let codecs = probe_codec_libraries();
    SettingGroup::new()
        .title("Open-Source Codec Encoders")
        .description(
            "Availability of AOSP libldac, libfreeaptx, AAC, and SBC encoders on this system.",
        )
        .item(
            SettingItem::new(
                "LDAC (AOSP libldac)",
                SettingField::render(move |_, _, _| {
                    if codecs.ldac_available {
                        Tag::success().child("Available (990 / 660 / 330 kbps)")
                    } else {
                        Tag::secondary().child("Not Detected")
                    }
                }),
            )
            .description("24-bit / 96 kHz high-resolution Bluetooth audio encoding."),
        )
        .item(
            SettingItem::new(
                "aptX / aptX HD / aptX LL (libfreeaptx)",
                SettingField::render(move |_, _, _| {
                    if codecs.aptx_available {
                        Tag::success().child("Available")
                    } else {
                        Tag::secondary().child("Not Detected")
                    }
                }),
            )
            .description("Open-source Qualcomm aptX family encoder library."),
        )
        .item(
            SettingItem::new(
                "AAC & SBC XQ",
                SettingField::render(move |_, _, _| {
                    v_flex().child(if codecs.aac_available && codecs.sbc_available {
                        Tag::success().child("Available")
                    } else {
                        Tag::secondary().child("SBC Baseline")
                    })
                }),
            )
            .description("320 kbps AAC and Dual-Channel SBC XQ (551 kbps)."),
        )
}
