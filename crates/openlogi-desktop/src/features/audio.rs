//! The Audio tab of a headset: its sidetone level and Bluetooth / QCY / Razer controls.
//!
//! Sidetone plays the microphone back into the earcups, so the wearer hears
//! their own voice. The slider runs from 0 % (off) to 100 %, as HID++
//! `0x8300` documents.
//!
//! Bluetooth / QCY / Razer peripherals expose ANC modes, A2DP codec & quality,
//! on-board EQ, Game Mode (low latency), multipoint, voice prompts, Chroma BLE,
//! and sleep timers.

use gpui::{
    AnyElement, App, Context, Div, ElementId, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, px,
};
use gpui_kit::component::{
    Disableable as _, Icon, Selectable as _, button::ButtonVariants as _, h_flex, slider::Slider,
    v_flex,
};
use openhid_qcy::protocol::commands::AncMode;
use openlogi_core::hid::SidetoneLevel;

use crate::state::{AppState, DeviceKey, SidetoneLoad, StateEvent, StateEvents};
use crate::ui::commit_slider::{CommitSlider, SliderRange, SliderUnit};
use crate::ui::components::{PanelCard, Toggle, control_button, toggle_row};
use crate::ui::status::{retry_line, status_line};
use crate::ui::theme::{self, Palette, Typography as _};

/// The Audio tab's icon, from the shared action-icon set.
pub const AUDIO_ICON: &str = "action-icons/volume-2.svg";

/// The Audio tab's body, kept across frames for its sliders.
pub struct AudioPanel {
    sidetone: Option<DeviceSlider<SidetoneLevel>>,
    codec_quality: Option<DeviceSlider<u8>>,
    _state_obs: Subscription,
}

impl AudioPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let state_obs = AppState::repaint_on(cx, |event| {
            matches!(
                event,
                StateEvent::SidetoneChanged(_) | StateEvent::AudioChanged(_)
            )
        });
        Self {
            sidetone: None,
            codec_quality: None,
            _state_obs: state_obs,
        }
    }
}

impl Render for AudioPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        let sidetone_facts = SidetoneFacts::current(cx);
        if let Some(level) = sidetone_facts
            .as_ref()
            .and_then(SidetoneFacts::slider_level)
            && let Some(ref facts) = sidetone_facts
        {
            DeviceSlider::sync(
                &mut self.sidetone,
                &facts.key,
                SliderRange::new(SidetoneLevel::OFF, SidetoneLevel::MAX),
                level,
                window,
                cx,
                |_, level, cx| AppState::apply(cx, |s| s.commit_sidetone(level)),
            );
        } else {
            self.sidetone = None;
        }

        if let Some((key, step)) = AppState::try_read(cx).and_then(|s| {
            let r = s.current_record()?;
            Some((
                r.device_key(),
                s.current_audio_state().codec_quality_step.min(3),
            ))
        }) {
            DeviceSlider::sync(
                &mut self.codec_quality,
                &key,
                SliderRange::new(0u8, 3u8),
                step,
                window,
                cx,
                |_, step, cx| AppState::apply(cx, |s| s.commit_codec_quality_step(step)),
            );
        } else {
            self.codec_quality = None;
        }

        let (is_razer, is_qcy_or_bt) = AppState::try_read(cx)
            .and_then(AppState::current_record)
            .map_or((false, false), |r| {
                let razer = r.driver_id.as_deref() == Some("razer");
                let qcy = !razer
                    && (matches!(r.driver_id.as_deref(), Some("openhid-qcy" | "qcy"))
                        || matches!(r.kind, openlogi_core::device::DeviceKind::Headset));
                (razer, qcy)
            });

        let mut panel = v_flex().w_full().gap_4();

        if let Some(facts) = sidetone_facts {
            panel = panel.child(sidetone_section(facts, self.sidetone.as_ref(), pal));
        }

        if is_razer || is_qcy_or_bt {
            let audio_state = AppState::try_read(cx)
                .map(|s| s.current_audio_state())
                .unwrap_or_default();
            let (online, profile) = AppState::try_read(cx)
                .and_then(AppState::current_record)
                .map_or((false, openhid_bt_audio::GENERIC_HEADPHONE_PROFILE), |r| {
                    (
                        r.is_online(),
                        openhid_bt_audio::lookup_headphone(
                            &r.display_name,
                            r.registry_model_id.as_deref(),
                        ),
                    )
                });

            if is_razer {
                panel = panel
                    .child(render_razer_chroma_card(
                        audio_state.razer_led_mode,
                        online,
                        pal,
                    ))
                    .child(render_razer_standby_card(
                        audio_state.razer_standby,
                        online,
                        pal,
                    ));
            } else {
                if profile.has_anc {
                    panel = panel.child(render_anc_card(audio_state.anc_mode, online, pal));
                }
                panel = panel.child(render_codec_card(
                    audio_state.a2dp_codec,
                    audio_state.codec_quality_step,
                    self.codec_quality.as_ref(),
                    audio_state.sample_rate,
                    &profile,
                    online,
                    pal,
                ));
                if profile.has_onboard_eq {
                    panel = panel.child(render_eq_card(audio_state.eq_preset, online, pal));
                }
                panel = panel
                    .child(render_performance_card(
                        audio_state.game_mode,
                        audio_state.multipoint,
                        audio_state.ldac,
                        online,
                        pal,
                    ))
                    .child(render_hardware_card(
                        audio_state.prompt_volume,
                        audio_state.auto_power_off_minutes,
                        online,
                        pal,
                    ));
            }
        }

        panel
    }
}

/// Reusable per-device [`CommitSlider`] wrapper kept across frames so switching
/// devices rebuilds the slider while in-place updates sync its thumb.
struct DeviceSlider<T: SliderUnit> {
    key: DeviceKey,
    slider: CommitSlider<T>,
}

impl<T: SliderUnit> DeviceSlider<T> {
    fn sync<V: 'static>(
        current: &mut Option<Self>,
        key: &DeviceKey,
        range: SliderRange<T>,
        value: T,
        window: &mut Window,
        cx: &mut Context<V>,
        on_commit: impl Fn(&mut V, T, &mut Context<V>) + 'static,
    ) {
        if let Some(existing) = current.as_ref().filter(|e| &e.key == key) {
            existing.slider.sync(value, window, cx);
            return;
        }
        let slider = CommitSlider::new(range, value, cx, on_commit);
        *current = Some(Self {
            key: key.clone(),
            slider,
        });
    }
}

// ── Reusable Audio UI builders ────────────────────────────────────────────────

fn muted_caption(text: impl Into<SharedString>, pal: Palette) -> Div {
    div()
        .text_caption()
        .text_color(pal.text_muted)
        .child(text.into())
}

fn choice_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    online: bool,
    on_click: impl Fn(&mut App) + 'static,
) -> gpui_kit::component::button::Button {
    let mut btn = control_button(id)
        .label(label)
        .disabled(!online)
        .on_click(move |_, _, cx| on_click(cx));
    if selected {
        btn = btn.primary();
    }
    btn
}

fn choice_button_row<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    options: impl IntoIterator<Item = (T, SharedString)>,
    current: T,
    online: bool,
    commit: fn(&mut AppState, T) -> StateEvents,
) -> Div {
    h_flex()
        .flex_wrap()
        .gap_2()
        .children(options.into_iter().enumerate().map(|(ix, (value, label))| {
            choice_button(
                format!("{id_prefix}-{ix}"),
                label,
                current == value,
                online,
                move |cx| AppState::apply(cx, |s| commit(s, value)),
            )
        }))
}

fn audio_toggle_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    selected: bool,
    online: bool,
    pal: Palette,
    commit: fn(&mut AppState, bool) -> StateEvents,
) -> impl IntoElement {
    toggle_row(
        id,
        pal,
        title.into(),
        description.into(),
        Toggle::new(format!("{id}-toggle"))
            .selected(selected)
            .disabled(!online)
            .label((!online).then(|| tr!("common.unavailable")))
            .on_change(move |enabled, _window, cx| {
                AppState::apply(cx, |s| commit(s, *enabled));
            }),
    )
}

// ── Sidetone ──────────────────────────────────────────────────────────────────

struct SidetoneFacts {
    key: DeviceKey,
    load: SidetoneLoad,
    reachable: bool,
}

impl SidetoneFacts {
    fn current(cx: &App) -> Option<Self> {
        let state = AppState::try_read(cx)?;
        if !state.current_sidetone_supported() {
            return None;
        }
        let record = state.current_record()?;
        Some(Self {
            key: record.device_key(),
            load: state.current_sidetone_load(),
            reachable: state.current_sidetone_route().is_some(),
        })
    }

    fn slider_level(&self) -> Option<SidetoneLevel> {
        match &self.load {
            SidetoneLoad::Ready(level) if self.reachable => Some(**level),
            _ => None,
        }
    }
}

fn sidetone_section(
    facts: SidetoneFacts,
    slider: Option<&DeviceSlider<SidetoneLevel>>,
    pal: Palette,
) -> AnyElement {
    let shown = facts
        .slider_level()
        .map(|level| slider.map_or(level, |slider| slider.slider.shown(level)));
    let SidetoneFacts {
        key,
        load,
        reachable,
    } = facts;
    let body: AnyElement = match (load, slider) {
        _ if !reachable => {
            status_line(tr!("audio.device_offline_sidetone_is_unavailable"), pal).into_any_element()
        }
        (SidetoneLoad::Ready(_), Some(slider)) => Slider::new(slider.slider.slider())
            .horizontal()
            .into_any_element(),
        (SidetoneLoad::Ready(_), None) | (SidetoneLoad::Unknown | SidetoneLoad::Loading, _) => {
            status_line(tr!("audio.reading_sidetone"), pal).into_any_element()
        }
        (SidetoneLoad::Failed(_), _) => retry_line(
            "sidetone-retry",
            tr!("audio.couldnt_read_sidetone_click_to_retry"),
            move |cx| AppState::apply(cx, |state| state.retry_sidetone_read(&key)),
        )
        .into_any_element(),
        (SidetoneLoad::Unsupported(_), _) => {
            status_line(tr!("audio.sidetone_unsupported"), pal).into_any_element()
        }
    };
    v_flex()
        .gap_3()
        .w_full()
        .child(
            h_flex()
                .justify_between()
                .items_baseline()
                .child(
                    div()
                        .text_body()
                        .text_color(pal.text_muted)
                        .child(tr!("audio.sidetone")),
                )
                .children(shown.map(|level| {
                    div()
                        .text_body()
                        .text_color(pal.text_primary)
                        .child(tr!("audio.sidetone_percent", percent => level.percent()))
                })),
        )
        .child(body)
        .child(muted_caption(tr!("audio.sidetone_description"), pal))
        .into_any_element()
}

// ── Bluetooth / QCY / Razer Cards ─────────────────────────────────────────────

fn render_anc_card(current_mode: AncMode, online: bool, pal: Palette) -> impl IntoElement {
    let is_anc = matches!(
        current_mode,
        AncMode::Adaptive
            | AncMode::Indoor
            | AncMode::Commuting
            | AncMode::Noisy
            | AncMode::AntiWind
    );

    let top_modes = [
        (
            "anc-off",
            "Normal (Off)",
            matches!(current_mode, AncMode::Off),
            AncMode::Off,
        ),
        ("anc-active", "Noise Cancelling", is_anc, AncMode::Adaptive),
        (
            "anc-transparency",
            "Transparency",
            matches!(current_mode, AncMode::Transparency),
            AncMode::Transparency,
        ),
    ];

    let mode_buttons = h_flex()
        .w_full()
        .gap_2()
        .children(top_modes.into_iter().map(|(id, label, selected, mode)| {
            choice_button(id, label, selected, online, move |cx| {
                AppState::apply(cx, |s| s.commit_audio_anc(mode));
            })
            .flex_1()
        }));

    let scenes = [
        (AncMode::Adaptive, "Adaptive".into()),
        (AncMode::Indoor, "Indoor".into()),
        (AncMode::Commuting, "Commuting".into()),
        (AncMode::Noisy, "Noisy / Crowd".into()),
        (AncMode::AntiWind, "Anti-Wind".into()),
    ];

    let scenes_row = is_anc.then(|| {
        v_flex()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(pal.border)
            .child(muted_caption("ANC Tuning Scene", pal))
            .child(choice_button_row(
                "anc-scene",
                scenes,
                current_mode,
                online,
                AppState::commit_audio_anc,
            ))
    });

    PanelCard::new(
        "Active Noise Cancellation",
        Icon::empty().path(AUDIO_ICON),
        v_flex()
            .gap_3()
            .child(muted_caption(
                "Toggle ambient sound suppression or transparency passthrough.",
                pal,
            ))
            .child(mode_buttons)
            .children(scenes_row),
    )
}

fn render_performance_card(
    game_mode: bool,
    multipoint: bool,
    ldac: bool,
    online: bool,
    pal: Palette,
) -> impl IntoElement {
    PanelCard::new(
        "Audio & Performance",
        Icon::empty().path("action-icons/gauge.svg"),
        v_flex()
            .gap_4()
            .child(audio_toggle_row(
                "game-mode",
                "Low-Latency Game Mode",
                "Reduces Bluetooth audio latency down to ~68ms for synchronized gaming and video.",
                game_mode,
                online,
                pal,
                AppState::commit_audio_game_mode,
            ))
            .child(audio_toggle_row(
                "ldac",
                "LDAC High-Resolution Codec",
                "Enables 990 kbps high-bitrate streaming for lossless audio fidelity.",
                ldac,
                online,
                pal,
                AppState::commit_audio_ldac,
            ))
            .child(audio_toggle_row(
                "multipoint",
                "Dual-Device Multipoint",
                "Maintains concurrent connections with two host devices simultaneously.",
                multipoint,
                online,
                pal,
                AppState::commit_audio_multipoint,
            )),
    )
}

fn render_hardware_card(
    prompt_volume: u8,
    auto_off_minutes: u16,
    online: bool,
    pal: Palette,
) -> impl IntoElement {
    let volume_row = h_flex()
        .justify_between()
        .items_center()
        .gap_4()
        .child(
            v_flex()
                .flex_1()
                .child(div().text_body().child("Voice Prompt Volume"))
                .child(muted_caption(
                    "Adjust volume level of built-in spoken notification prompts (1 - 15).",
                    pal,
                )),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    control_button("vol-down")
                        .label("-")
                        .disabled(!online || prompt_volume <= 1)
                        .on_click(move |_, _, cx| {
                            let next = prompt_volume.saturating_sub(1).max(1);
                            AppState::apply(cx, |s| s.commit_audio_prompt_volume(next));
                        }),
                )
                .child(
                    div()
                        .min_w(px(28.))
                        .text_center()
                        .text_subheading()
                        .child(prompt_volume.to_string()),
                )
                .child(
                    control_button("vol-up")
                        .label("+")
                        .disabled(!online || prompt_volume >= 15)
                        .on_click(move |_, _, cx| {
                            let next = prompt_volume.saturating_add(1).min(15);
                            AppState::apply(cx, |s| s.commit_audio_prompt_volume(next));
                        }),
                ),
        );

    let timeouts = [
        (0u16, "Disabled".into()),
        (10, "10 min".into()),
        (20, "20 min".into()),
        (30, "30 min".into()),
        (60, "60 min".into()),
    ];
    let auto_off_row = v_flex()
        .gap_2()
        .pt_2()
        .border_t_1()
        .border_color(pal.border)
        .child(
            v_flex()
                .child(div().text_body().child("Auto Power-Off (Sleep Timer)"))
                .child(muted_caption(
                    "Automatically power down the headset when disconnected to preserve battery.",
                    pal,
                )),
        )
        .child(choice_button_row(
            "auto-off",
            timeouts,
            auto_off_minutes,
            online,
            AppState::commit_audio_power_off,
        ));

    PanelCard::new(
        "Device Configuration & Power",
        Icon::empty().path("action-icons/settings.svg"),
        v_flex().gap_4().child(volume_row).child(auto_off_row),
    )
}

fn render_razer_chroma_card(
    current_mode: openhid_razer::protocol::commands::RazerLedMode,
    online: bool,
    pal: Palette,
) -> impl IntoElement {
    use openhid_razer::protocol::commands::{RazerLedMode, RgbColor};

    let presets = [
        (RazerLedMode::Off, "Off".into()),
        (RazerLedMode::Spectrum, "Spectrum".into()),
        (
            RazerLedMode::Static(RgbColor::RAZER_GREEN),
            "Razer Green".into(),
        ),
        (
            RazerLedMode::AudioMeter(RgbColor::RAZER_GREEN),
            "Audio Meter".into(),
        ),
    ];

    PanelCard::new(
        "Razer Chroma BLE",
        Icon::empty().path("action-icons/sparkles.svg"),
        v_flex()
            .gap_3()
            .child(muted_caption(
                "Control earcup Chroma lighting over Bluetooth Low Energy.",
                pal,
            ))
            .child(choice_button_row(
                "razer-led",
                presets,
                current_mode,
                online,
                AppState::commit_razer_led,
            )),
    )
}

fn render_razer_standby_card(
    current_standby: openhid_razer::protocol::commands::AutoStandby,
    online: bool,
    pal: Palette,
) -> impl IntoElement {
    use openhid_razer::protocol::commands::AutoStandby;

    let options = [
        AutoStandby::Never,
        AutoStandby::Minutes5,
        AutoStandby::Minutes15,
        AutoStandby::Minutes30,
        AutoStandby::Minutes45,
        AutoStandby::Minutes60,
    ]
    .into_iter()
    .map(|d| (d, d.label().into()));

    PanelCard::new(
        "Power & Auto-Standby",
        Icon::empty().path("action-icons/settings.svg"),
        v_flex()
            .gap_3()
            .child(muted_caption(
                "Automatically power off the headset after inactivity.",
                pal,
            ))
            .child(choice_button_row(
                "razer-standby",
                options,
                current_standby,
                online,
                AppState::commit_razer_standby,
            )),
    )
}

fn codec_quality_label(codec: openhid_bt_audio::A2dpCodec, step: u8) -> Option<&'static str> {
    use openhid_bt_audio::A2dpCodec;
    let labels: [&str; 4] = match codec {
        A2dpCodec::Ldac => [
            "Adaptive (ABR)",
            "330 kbps (Connection)",
            "660 kbps (Balanced)",
            "990 kbps (Max Quality)",
        ],
        A2dpCodec::AptxAdaptive => [
            "279 kbps (Low Latency)",
            "330 kbps (Balanced)",
            "380 kbps (High)",
            "420 kbps (Max Quality)",
        ],
        A2dpCodec::Aac => ["128 kbps", "192 kbps", "256 kbps", "320 kbps (Max Quality)"],
        A2dpCodec::Sbc | A2dpCodec::SbcXq => [
            "229 kbps (Bitpool 35)",
            "300 kbps (Bitpool 45)",
            "328 kbps (Bitpool 53)",
            "551 kbps (SBC XQ Max)",
        ],
        _ => return None,
    };
    Some(labels[usize::from(step.min(3))])
}

fn render_codec_card(
    current_codec: openhid_bt_audio::A2dpCodec,
    quality_step: u8,
    quality_slider: Option<&DeviceSlider<u8>>,
    current_sample_rate: openhid_bt_audio::SampleRate,
    profile: &openhid_bt_audio::HeadphoneProfile,
    online: bool,
    pal: Palette,
) -> impl IntoElement {
    use openhid_bt_audio::{A2dpCodec, SampleRate, resolve_effective_codec};

    let effective_codec = resolve_effective_codec(current_codec, profile);
    let shown_step = quality_slider.map_or(quality_step, |s| s.slider.shown(quality_step));

    let codec_options = std::iter::once(A2dpCodec::Auto)
        .chain(profile.supported_codecs.iter().copied())
        .map(|c| (c, c.short_name().into()));
    let sr_options = SampleRate::ALL
        .iter()
        .copied()
        .map(|sr| (sr, sr.label().into()));

    let mut body = v_flex()
        .gap_3()
        .child(muted_caption(
            format!(
                "Active codec: {} — select A2DP codec, bitrate quality, and sample rate.",
                effective_codec.label()
            ),
            pal,
        ))
        .child(choice_button_row(
            "a2dp-codec",
            codec_options,
            current_codec,
            online,
            AppState::commit_audio_codec,
        ));

    if let Some(q_label) = codec_quality_label(effective_codec, shown_step) {
        let mut q_section = v_flex().gap_1().child(
            h_flex()
                .justify_between()
                .items_center()
                .child(muted_caption(
                    format!("{} Bitrate / Quality", effective_codec.short_name()),
                    pal,
                ))
                .child(div().text_caption().child(q_label)),
        );
        if let Some(slider) = quality_slider {
            q_section = q_section.child(
                Slider::new(slider.slider.slider())
                    .horizontal()
                    .disabled(!online),
            );
        }
        body = body.child(q_section);
    }

    body = body.child(
        v_flex()
            .gap_1()
            .child(muted_caption("Sample Rate", pal))
            .child(choice_button_row(
                "a2dp-sr",
                sr_options,
                current_sample_rate,
                online,
                AppState::commit_sample_rate,
            )),
    );

    PanelCard::new(
        "Bluetooth Codec & Quality",
        Icon::empty().path(AUDIO_ICON),
        body,
    )
}

fn render_eq_card(current_preset: u8, online: bool, pal: Palette) -> impl IntoElement {
    let presets = [
        (0u8, "Default".into()),
        (1, "Pop".into()),
        (2, "Bass".into()),
        (3, "Rock".into()),
        (4, "Soft".into()),
        (5, "Classic".into()),
    ];

    PanelCard::new(
        "On-Board Equalizer",
        Icon::empty().path("action-icons/gauge.svg"),
        v_flex()
            .gap_3()
            .child(muted_caption(
                "Switch on-board DSP equalizer presets stored on the headset.",
                pal,
            ))
            .child(choice_button_row(
                "eq-preset",
                presets,
                current_preset,
                online,
                AppState::commit_eq_preset,
            )),
    )
}
