use crate::state;
use crate::widgets::{
    make_advanced_expander, make_divider, make_page_header, make_page_scroll, make_section_card,
    pass_scroll_to_parent, set_css_flag, ToastController, QuickGuide, SettingRow,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Align, Box as GtkBox, Button, DropDown, Label, Orientation, Scale, ScrolledWindow,
    StringList, Switch,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone)]
struct AudioDevice {
    id: String,
    name: String,
    is_default: bool,
}

#[derive(Debug, Clone)]
struct AudioDevicesSnapshot {
    outputs: Vec<AudioDevice>,
    inputs: Vec<AudioDevice>,
}

#[derive(Debug, Clone)]
struct MasterAudioState {
    available: bool,
    volume_pct: u32,
    muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixerBackend {
    Pactl,
    Wpctl,
}

#[derive(Debug, Clone)]
struct AppStream {
    id: String,
    name: String,
    volume_pct: u32,
    muted: bool,
    backend: MixerBackend,
}

#[derive(Debug, Clone)]
struct DisplayOutputInfo {
    name: String,
    resolution: String,
    scale: f64,
}

#[derive(Debug, Clone)]
struct BrightnessState {
    available: bool,
    percent: u32,
}

#[derive(Debug, Clone)]
struct NightLightState {
    installed: bool,
    running: bool,
}

#[derive(Debug, Clone)]
struct PowerProfileState {
    available: bool,
    active: String,
}

#[derive(Debug, Clone)]
struct BatteryLimitState {
    path: Option<PathBuf>,
    limit_enabled: bool,
}

fn parse_wpctl_volume(raw: &str) -> Option<(u32, bool)> {
    let line = raw.lines().next()?.trim();
    let rest = line.strip_prefix("Volume:")?.trim();
    let muted = rest.contains("[MUTED]");
    let num_str = rest.split_whitespace().next()?;
    let val = num_str.parse::<f64>().ok()?;
    Some(((val * 100.0).round().clamp(0.0, 100.0) as u32, muted))
}

fn query_audio_devices() -> AudioDevicesSnapshot {
    let mut outputs = Vec::new();
    let mut inputs = Vec::new();
    let Ok(out) = Command::new("wpctl").arg("status").output() else {
        return AudioDevicesSnapshot { outputs, inputs };
    };
    if !out.status.success() {
        return AudioDevicesSnapshot { outputs, inputs };
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut in_audio = false;
    let mut section = "";

    for line in text.lines() {
        if line.starts_with("Audio") {
            in_audio = true;
            section = "";
            continue;
        }
        if in_audio
            && !line.is_empty()
            && line
                .chars()
                .next()
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
        {
            break;
        }
        if !in_audio {
            continue;
        }

        let trimmed = line
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─'));
        if trimmed.starts_with("Sinks:") {
            section = "sinks";
            continue;
        } else if trimmed.starts_with("Sources:") {
            section = "sources";
            continue;
        } else if trimmed.starts_with("Filters:")
            || trimmed.starts_with("Streams:")
            || trimmed.starts_with("Sink endpoints:")
            || trimmed.starts_with("Source endpoints:")
        {
            section = "";
            continue;
        }

        if section.is_empty() {
            continue;
        }
        let is_default = trimmed.starts_with('*');
        let cleaned = trimmed.trim_start_matches('*').trim();
        let Some((id_part, rest)) = cleaned.split_once('.') else {
            continue;
        };
        let id = id_part.trim();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let name = rest
            .split('[')
            .next()
            .unwrap_or(rest)
            .trim()
            .to_string();
        if name.is_empty() || name.to_ascii_lowercase().contains(".monitor") {
            continue;
        }
        let dev = AudioDevice {
            id: id.to_string(),
            name,
            is_default,
        };
        if section == "sinks" {
            outputs.push(dev);
        } else {
            inputs.push(dev);
        }
    }

    AudioDevicesSnapshot { outputs, inputs }
}

fn query_master_audio() -> MasterAudioState {
    let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    else {
        return MasterAudioState {
            available: false,
            volume_pct: 50,
            muted: false,
        };
    };
    if !out.status.success() {
        return MasterAudioState {
            available: false,
            volume_pct: 50,
            muted: false,
        };
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    match parse_wpctl_volume(&txt) {
        Some((pct, muted)) => MasterAudioState {
            available: true,
            volume_pct: pct,
            muted,
        },
        None => MasterAudioState {
            available: false,
            volume_pct: 50,
            muted: false,
        },
    }
}

fn parse_pactl_sink_inputs(raw: &str) -> Vec<AppStream> {
    let mut streams = Vec::new();
    let mut cur_id: Option<String> = None;
    let mut cur_name: Option<String> = None;
    let mut cur_media: Option<String> = None;
    let mut cur_vol: u32 = 100;
    let mut cur_muted = false;

    let flush = |streams: &mut Vec<AppStream>,
                 id: &mut Option<String>,
                 name: &mut Option<String>,
                 media: &mut Option<String>,
                 vol: &mut u32,
                 muted: &mut bool| {
        if let Some(id_val) = id.take() {
            let label = name
                .take()
                .or_else(|| media.take())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Audio Stream #{}", id_val));
            streams.push(AppStream {
                id: id_val,
                name: label,
                volume_pct: (*vol).clamp(0, 100),
                muted: *muted,
                backend: MixerBackend::Pactl,
            });
            *vol = 100;
            *muted = false;
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Sink Input #") {
            flush(
                &mut streams,
                &mut cur_id,
                &mut cur_name,
                &mut cur_media,
                &mut cur_vol,
                &mut cur_muted,
            );
            cur_id = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Mute:") {
            cur_muted = rest.trim().eq_ignore_ascii_case("yes");
        } else if let Some(rest) = trimmed.strip_prefix("Volume:") {
            for tok in rest.split_whitespace() {
                if let Some(pct_str) = tok.strip_suffix('%') {
                    if let Ok(v) = pct_str.parse::<u32>() {
                        cur_vol = v.clamp(0, 100);
                        break;
                    }
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("application.name =") {
            cur_name = Some(rest.trim().trim_matches('"').to_string());
        } else if let Some(rest) = trimmed.strip_prefix("media.name =") {
            cur_media = Some(rest.trim().trim_matches('"').to_string());
        }
    }
    flush(
        &mut streams,
        &mut cur_id,
        &mut cur_name,
        &mut cur_media,
        &mut cur_vol,
        &mut cur_muted,
    );
    streams
}

fn query_wpctl_streams() -> Vec<AppStream> {
    let Ok(out) = Command::new("wpctl").arg("status").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut in_audio = false;
    let mut in_streams = false;
    let mut streams = Vec::new();

    for line in text.lines() {
        let stripped = line
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─' | '*'));
        if line.starts_with("Audio") {
            in_audio = true;
            in_streams = false;
            continue;
        }
        if in_audio
            && !line.is_empty()
            && line
                .chars()
                .next()
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
        {
            break;
        }
        if !in_audio {
            continue;
        }
        if stripped.contains("Streams:") {
            in_streams = true;
            continue;
        }
        if in_streams {
            if stripped.is_empty() {
                break;
            }
            if let Some((id_part, rest)) = stripped.split_once('.') {
                let id_trim = id_part.trim();
                if !id_trim.is_empty() && id_trim.chars().all(|c| c.is_ascii_digit()) {
                    let name = rest.split('[').next().unwrap_or(rest).trim().to_string();
                    if name.is_empty()
                        || name.starts_with("output_")
                        || name.starts_with("input_")
                        || name.starts_with("monitor_")
                    {
                        continue;
                    }
                    let (vol, muted) = Command::new("wpctl")
                        .args(["get-volume", id_trim])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .and_then(|o| parse_wpctl_volume(&String::from_utf8_lossy(&o.stdout)))
                        .unwrap_or((100, false));
                    streams.push(AppStream {
                        id: id_trim.to_string(),
                        name,
                        volume_pct: vol,
                        muted,
                        backend: MixerBackend::Wpctl,
                    });
                }
            }
        }
    }
    streams
}

fn query_app_streams() -> Vec<AppStream> {
    if let Ok(out) = Command::new("pactl").args(["list", "sink-inputs"]).output() {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            return parse_pactl_sink_inputs(&txt);
        }
    }
    query_wpctl_streams()
}

fn query_primary_output() -> Option<DisplayOutputInfo> {
    let out = Command::new("niri").args(["msg", "-j", "outputs"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let val = serde_json::from_slice::<serde_json::Value>(&out.stdout).ok()?;
    let obj = val.as_object()?;
    let (name, info) = obj.iter().next()?;
    let logical = info.get("logical");
    let scale = logical
        .and_then(|l| l.get("scale"))
        .and_then(|s| s.as_f64())
        .unwrap_or(1.0);
    let resolution = if let Some(modes) = info.get("modes").and_then(|m| m.as_array()) {
        let cur_idx = info
            .get("current_mode")
            .and_then(|i| i.as_u64())
            .unwrap_or(0) as usize;
        modes
            .get(cur_idx)
            .or_else(|| modes.first())
            .and_then(|m| {
                let w = m.get("width")?.as_u64()?;
                let h = m.get("height")?.as_u64()?;
                Some(format!("{}×{}", w, h))
            })
            .unwrap_or_else(|| "Active".to_string())
    } else {
        "Active".to_string()
    };

    Some(DisplayOutputInfo {
        name: name.clone(),
        resolution,
        scale,
    })
}

fn query_brightness() -> BrightnessState {
    let Ok(out) = Command::new("brightnessctl").arg("-m").output() else {
        return BrightnessState {
            available: false,
            percent: 70,
        };
    };
    if !out.status.success() {
        return BrightnessState {
            available: false,
            percent: 70,
        };
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let line = txt.lines().next().unwrap_or("");
    let pct = line
        .split(',')
        .find_map(|field| field.trim().strip_suffix('%')?.parse::<u32>().ok());
    match pct {
        Some(p) => BrightnessState {
            available: true,
            percent: p.clamp(5, 100),
        },
        None => BrightnessState {
            available: false,
            percent: 70,
        },
    }
}

fn query_night_light() -> NightLightState {
    let installed = Command::new("sh")
        .args(["-c", "command -v wlsunset >/dev/null 2>&1"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let running = if installed {
        Command::new("pgrep")
            .args(["-x", "wlsunset"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        false
    };
    NightLightState { installed, running }
}

fn query_power_profile() -> PowerProfileState {
    let Ok(out) = Command::new("powerprofilesctl").arg("get").output() else {
        return PowerProfileState {
            available: false,
            active: "balanced".to_string(),
        };
    };
    if !out.status.success() {
        return PowerProfileState {
            available: false,
            active: "balanced".to_string(),
        };
    }
    let active = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if active.is_empty() {
        PowerProfileState {
            available: false,
            active: "balanced".to_string(),
        }
    } else {
        PowerProfileState {
            available: true,
            active,
        }
    }
}

fn query_battery_limit() -> BatteryLimitState {
    let base = Path::new("/sys/class/power_supply");
    if let Ok(entries) = fs::read_dir(base) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("BAT"))
                    .unwrap_or(false)
            })
            .collect();
        dirs.sort();
        for dir in dirs {
            let threshold_path = dir.join("charge_control_end_threshold");
            if threshold_path.exists() {
                let val = fs::read_to_string(&threshold_path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(100);
                return BatteryLimitState {
                    path: Some(threshold_path),
                    limit_enabled: val <= 85,
                };
            }
        }
    }
    BatteryLimitState {
        path: None,
        limit_enabled: false,
    }
}

fn render_app_streams(container: &GtkBox, streams: Vec<AppStream>, toast: &ToastController) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    if streams.is_empty() {
        let empty = Label::new(Some("No apps currently playing audio."));
        empty.add_css_class("muted-label");
        empty.set_halign(Align::Start);
        empty.set_xalign(0.0);
        container.append(&empty);
        return;
    }

    for stream in streams {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.add_css_class("mixer-row");
        row.set_valign(Align::Center);

        let name_lbl = Label::new(Some(&stream.name));
        name_lbl.add_css_class("setting-title");
        name_lbl.set_halign(Align::Start);
        name_lbl.set_xalign(0.0);
        name_lbl.set_hexpand(true);
        name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let mute_btn = Button::with_label(if stream.muted { "🔇" } else { "🔊" });
        mute_btn.add_css_class("eye-btn");

        let adj = Adjustment::new(stream.volume_pct as f64, 0.0, 100.0, 1.0, 5.0, 0.0);
        let scale = Scale::new(Orientation::Horizontal, Some(&adj));
        scale.set_draw_value(false);
        scale.set_size_request(130, -1);
        pass_scroll_to_parent(&scale);

        let pct_lbl = Label::new(Some(&format!("{}%", stream.volume_pct)));
        pct_lbl.add_css_class("value-pill");
        pct_lbl.set_xalign(1.0);

        let sid_mute = stream.id.clone();
        let backend = stream.backend;
        let muted_state = Rc::new(Cell::new(stream.muted));
        let muted_c = muted_state.clone();
        let mb_c = mute_btn.clone();
        let t_mute = toast.clone();
        mute_btn.connect_clicked(move |_| {
            let sid = sid_mute.clone();
            let target_muted = !muted_c.get();
            muted_c.set(target_muted);
            mb_c.set_label(if target_muted { "🔇" } else { "🔊" });
            let t_done = t_mute.clone();
            state::spawn_bg(
                move || {
                    let res = match backend {
                        MixerBackend::Pactl => Command::new("pactl")
                            .args(["set-sink-input-mute", &sid, "toggle"])
                            .output(),
                        MixerBackend::Wpctl => Command::new("wpctl")
                            .args(["set-mute", &sid, "toggle"])
                            .output(),
                    };
                    res.map(|o| o.status.success()).unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not toggle app audio.");
                    }
                },
            );
        });

        let sid_vol = stream.id.clone();
        let pct_c = pct_lbl.clone();
        let debounce_gen = Rc::new(Cell::new(0u64));
        let t_vol = toast.clone();
        scale.connect_value_changed(move |sc| {
            let pct = sc.value().round().clamp(0.0, 100.0) as u32;
            pct_c.set_text(&format!("{}%", pct));
            let next = debounce_gen.get().wrapping_add(1);
            debounce_gen.set(next);
            let gen_c = debounce_gen.clone();
            let sid = sid_vol.clone();
            let t_done = t_vol.clone();
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if gen_c.get() != next {
                    return;
                }
                state::spawn_bg(
                    move || {
                        let arg = format!("{}%", pct);
                        let res = match backend {
                            MixerBackend::Pactl => Command::new("pactl")
                                .args(["set-sink-input-volume", &sid, &arg])
                                .output(),
                            MixerBackend::Wpctl => Command::new("wpctl")
                                .args(["set-volume", "-l", "1.0", &sid, &arg])
                                .output(),
                        };
                        res.map(|o| o.status.success()).unwrap_or(false)
                    },
                    move |ok| {
                        if !ok {
                            t_done.show_error("Could not update app volume.");
                        }
                    },
                );
            });
        });

        row.append(&name_lbl);
        row.append(&mute_btn);
        row.append(&scale);
        row.append(&pct_lbl);
        container.append(&row);
    }
}

pub fn build_page(guide: &QuickGuide, toast: &ToastController) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "Sound, Display & Power",
        "Choose speakers and microphones, tune screen brightness, and balance power.",
    ));

    // ── Audio Card: Output, Input & Master Volume ────────────────────────────
    let audio_card = make_section_card(
        "Audio",
        Some("Select your active speaker and microphone devices and adjust volume."),
    );

    let out_dd = DropDown::new(Some(StringList::new(&["Detecting…"])), gtk4::Expression::NONE);
    out_dd.set_sensitive(false);
    out_dd.set_size_request(230, -1);
    pass_scroll_to_parent(&out_dd);

    let in_dd = DropDown::new(Some(StringList::new(&["Detecting…"])), gtk4::Expression::NONE);
    in_dd.set_sensitive(false);
    in_dd.set_size_request(230, -1);
    pass_scroll_to_parent(&in_dd);

    audio_card.append(
        SettingRow::new(
            guide,
            "Output Device",
            "Speakers or headphones used for playback.",
            "",
            None,
            &out_dd,
        )
        .widget(),
    );
    audio_card.append(&make_divider());
    audio_card.append(
        SettingRow::new(
            guide,
            "Input Device",
            "Microphone used for calls and voice apps.",
            "",
            None,
            &in_dd,
        )
        .widget(),
    );
    audio_card.append(&make_divider());

    let out_guard = Rc::new(Cell::new(true));
    let in_guard = Rc::new(Cell::new(true));
    let out_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let in_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let o_dd = out_dd.clone();
        let i_dd = in_dd.clone();
        let o_g = out_guard.clone();
        let i_g = in_guard.clone();
        let o_ids = out_ids.clone();
        let i_ids = in_ids.clone();

        state::spawn_bg(query_audio_devices, move |snap| {
            if !snap.outputs.is_empty() {
                let names: Vec<&str> = snap.outputs.iter().map(|d| d.name.as_str()).collect();
                o_dd.set_model(Some(&StringList::new(&names)));
                let sel = snap.outputs.iter().position(|d| d.is_default).unwrap_or(0);
                o_dd.set_selected(sel as u32);
                *o_ids.borrow_mut() = snap.outputs.into_iter().map(|d| d.id).collect();
                o_dd.set_sensitive(true);
            } else {
                o_dd.set_model(Some(&StringList::new(&["No output devices"])));
            }
            o_g.set(false);

            if !snap.inputs.is_empty() {
                let names: Vec<&str> = snap.inputs.iter().map(|d| d.name.as_str()).collect();
                i_dd.set_model(Some(&StringList::new(&names)));
                let sel = snap.inputs.iter().position(|d| d.is_default).unwrap_or(0);
                i_dd.set_selected(sel as u32);
                *i_ids.borrow_mut() = snap.inputs.into_iter().map(|d| d.id).collect();
                i_dd.set_sensitive(true);
            } else {
                i_dd.set_model(Some(&StringList::new(&["No input devices"])));
            }
            i_g.set(false);
        });
    }

    {
        let g_c = out_guard.clone();
        let ids_c = out_ids.clone();
        let t_c = toast.clone();
        out_dd.connect_selected_notify(move |dd| {
            if g_c.get() {
                return;
            }
            let Some(dev_id) = ids_c.borrow().get(dd.selected() as usize).cloned() else {
                return;
            };
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("wpctl")
                        .args(["set-default", &dev_id])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not switch audio output.");
                    }
                },
            );
        });
    }

    {
        let g_c = in_guard.clone();
        let ids_c = in_ids.clone();
        let t_c = toast.clone();
        in_dd.connect_selected_notify(move |dd| {
            if g_c.get() {
                return;
            }
            let Some(dev_id) = ids_c.borrow().get(dd.selected() as usize).cloned() else {
                return;
            };
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("wpctl")
                        .args(["set-default", &dev_id])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not switch microphone.");
                    }
                },
            );
        });
    }

    // Master Volume
    let master_guard = Rc::new(Cell::new(false));
    let master_muted = Rc::new(Cell::new(false));
    let master_ctrl = GtkBox::new(Orientation::Horizontal, 8);
    master_ctrl.set_valign(Align::Center);
    let mute_btn = Button::with_label("🔊");
    mute_btn.add_css_class("eye-btn");
    mute_btn.set_sensitive(false);
    let vol_adj = Adjustment::new(50.0, 0.0, 100.0, 1.0, 5.0, 0.0);
    let vol_scale = Scale::new(Orientation::Horizontal, Some(&vol_adj));
    vol_scale.set_draw_value(false);
    vol_scale.set_size_request(150, -1);
    vol_scale.set_sensitive(false);
    pass_scroll_to_parent(&vol_scale);
    let vol_pct_lbl = Label::new(Some("—"));
    vol_pct_lbl.add_css_class("value-pill");
    vol_pct_lbl.set_xalign(1.0);

    master_ctrl.append(&mute_btn);
    master_ctrl.append(&vol_scale);
    master_ctrl.append(&vol_pct_lbl);

    let audio_status_lbl = Label::new(Some("Checking audio output…"));
    audio_status_lbl.add_css_class("setting-subtitle");
    audio_status_lbl.set_halign(Align::Start);
    audio_status_lbl.set_xalign(0.0);

    audio_card.append(
        SettingRow::new(
            guide,
            "Master Volume",
            "Overall system playback level.",
            "",
            None,
            &master_ctrl,
        )
        .widget(),
    );
    audio_card.append(&audio_status_lbl);
    body.append(&audio_card);

    {
        let g_c = master_guard.clone();
        let m_c = master_muted.clone();
        let sc_c = vol_scale.clone();
        let mb_c = mute_btn.clone();
        let pl_c = vol_pct_lbl.clone();
        let st_c = audio_status_lbl.clone();
        state::spawn_bg(query_master_audio, move |st| {
            if st.available {
                g_c.set(true);
                sc_c.set_value(st.volume_pct as f64);
                sc_c.set_sensitive(true);
                mb_c.set_sensitive(true);
                m_c.set(st.muted);
                mb_c.set_label(if st.muted { "🔇" } else { "🔊" });
                pl_c.set_text(&format!("{}%", st.volume_pct));
                st_c.set_visible(false);
                g_c.set(false);
            } else {
                st_c.set_text("No active audio output detected.");
                st_c.set_visible(true);
            }
        });
    }

    {
        let g_c = master_guard.clone();
        let pl_c = vol_pct_lbl.clone();
        let vol_gen = Rc::new(Cell::new(0u64));
        let t_c = toast.clone();
        vol_scale.connect_value_changed(move |sc| {
            if g_c.get() {
                return;
            }
            let pct = sc.value().round().clamp(0.0, 100.0) as u32;
            pl_c.set_text(&format!("{}%", pct));
            let next = vol_gen.get().wrapping_add(1);
            vol_gen.set(next);
            let gen_c = vol_gen.clone();
            let t_done = t_c.clone();
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if gen_c.get() != next {
                    return;
                }
                state::spawn_bg(
                    move || {
                        let arg = format!("{}%", pct);
                        Command::new("wpctl")
                            .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &arg])
                            .output()
                            .map(|o| o.status.success())
                            .unwrap_or(false)
                    },
                    move |ok| {
                        if !ok {
                            t_done.show_error("Could not change master volume.");
                        }
                    },
                );
            });
        });
    }

    {
        let m_c = master_muted.clone();
        let mb_c = mute_btn.clone();
        let t_c = toast.clone();
        mute_btn.connect_clicked(move |_| {
            let next_muted = !m_c.get();
            m_c.set(next_muted);
            mb_c.set_label(if next_muted { "🔇" } else { "🔊" });
            let t_done = t_c.clone();
            state::spawn_bg(
                || {
                    Command::new("wpctl")
                        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not toggle mute.");
                    }
                },
            );
        });
    }

    // ── Per-App Audio Mixer ──────────────────────────────────────────────────
    let mixer_card = make_section_card("", None);
    let mixer_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let mixer_titles = GtkBox::new(Orientation::Vertical, 2);
    mixer_titles.set_hexpand(true);
    let m_t = Label::new(Some("Per-App Audio Mixer"));
    m_t.add_css_class("section-title");
    m_t.set_halign(Align::Start);
    m_t.set_xalign(0.0);
    let m_s = Label::new(Some("Fine-tune volume for each app currently playing audio."));
    m_s.add_css_class("section-subtitle");
    m_s.set_halign(Align::Start);
    m_s.set_xalign(0.0);
    mixer_titles.append(&m_t);
    mixer_titles.append(&m_s);

    let mixer_refresh_btn = Button::with_label("Refresh");
    mixer_refresh_btn.add_css_class("action-btn");
    mixer_refresh_btn.set_valign(Align::Center);
    mixer_hdr.append(&mixer_titles);
    mixer_hdr.append(&mixer_refresh_btn);
    mixer_card.append(&mixer_hdr);

    let mixer_list = GtkBox::new(Orientation::Vertical, 8);
    let mixer_loading = Label::new(Some("Checking active audio apps…"));
    mixer_loading.add_css_class("muted-label");
    mixer_loading.set_halign(Align::Start);
    mixer_list.append(&mixer_loading);
    mixer_card.append(&mixer_list);
    body.append(&mixer_card);

    let refresh_mixer = {
        let list_c = mixer_list.clone();
        let toast_c = toast.clone();
        let btn_c = mixer_refresh_btn.clone();
        Rc::new(move || {
            btn_c.set_sensitive(false);
            let l_done = list_c.clone();
            let t_done = toast_c.clone();
            let b_done = btn_c.clone();
            state::spawn_bg(query_app_streams, move |streams| {
                b_done.set_sensitive(true);
                render_app_streams(&l_done, streams, &t_done);
            });
        })
    };
    refresh_mixer();
    {
        let r_c = refresh_mixer.clone();
        mixer_refresh_btn.connect_clicked(move |_| r_c());
    }

    // ── Display & Power Card ─────────────────────────────────────────────────
    let display_card = make_section_card(
        "Display & Power",
        Some("Adjust display size, screen brightness, and performance mode."),
    );

    let output_name_slot: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let output_info_lbl = Label::new(Some("Detecting display…"));
    output_info_lbl.add_css_class("setting-subtitle");
    output_info_lbl.set_halign(Align::Start);
    output_info_lbl.set_xalign(0.0);

    let scale_row = GtkBox::new(Orientation::Horizontal, 6);
    scale_row.set_valign(Align::Center);
    let scale_btns: Rc<RefCell<Vec<(f64, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    for &(val, label) in &[(1.0, "100%"), (1.25, "125%"), (1.5, "150%")] {
        let btn = Button::with_label(label);
        btn.add_css_class("pill-btn");
        btn.set_sensitive(false);

        let out_c = output_name_slot.clone();
        let btns_c = scale_btns.clone();
        let t_c = toast.clone();
        btn.connect_clicked(move |_| {
            let Some(out_name) = out_c.borrow().clone() else {
                return;
            };
            for &(bv, ref b) in btns_c.borrow().iter() {
                set_css_flag(b, "selected", (bv - val).abs() < 0.05);
            }
            let scale_arg = format!("{}", val);
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("niri")
                        .args(["msg", "output", &out_name, "scale", &scale_arg])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not apply display scale.");
                    }
                },
            );
        });

        scale_row.append(&btn);
        scale_btns.borrow_mut().push((val, btn));
    }

    display_card.append(
        SettingRow::new(
            guide,
            "Display Scale",
            "Resize text and interface elements for comfort.",
            "",
            None,
            &scale_row,
        )
        .widget(),
    );
    display_card.append(&output_info_lbl);
    display_card.append(&make_divider());

    {
        let out_slot = output_name_slot.clone();
        let info_lbl = output_info_lbl.clone();
        let btns_c = scale_btns.clone();
        state::spawn_bg(query_primary_output, move |res| match res {
            Some(info) => {
                info_lbl.set_text(&format!(
                    "Primary display: {} · {} · {:.0}%",
                    info.name,
                    info.resolution,
                    info.scale * 100.0
                ));
                *out_slot.borrow_mut() = Some(info.name);
                for &(bv, ref b) in btns_c.borrow().iter() {
                    b.set_sensitive(true);
                    set_css_flag(b, "selected", (bv - info.scale).abs() < 0.05);
                }
            }
            None => {
                info_lbl.set_text("Display scaling is unavailable in this environment.");
            }
        });
    }

    let bright_guard = Rc::new(Cell::new(false));
    let bright_ctrl = GtkBox::new(Orientation::Horizontal, 8);
    bright_ctrl.set_valign(Align::Center);
    let bright_adj = Adjustment::new(70.0, 5.0, 100.0, 1.0, 5.0, 0.0);
    let bright_scale = Scale::new(Orientation::Horizontal, Some(&bright_adj));
    bright_scale.set_draw_value(false);
    bright_scale.set_size_request(150, -1);
    bright_scale.set_sensitive(false);
    pass_scroll_to_parent(&bright_scale);
    let bright_pct_lbl = Label::new(Some("—"));
    bright_pct_lbl.add_css_class("value-pill");
    bright_pct_lbl.set_xalign(1.0);
    bright_ctrl.append(&bright_scale);
    bright_ctrl.append(&bright_pct_lbl);

    let bright_status_lbl = Label::new(Some("Checking screen backlight…"));
    bright_status_lbl.add_css_class("setting-subtitle");
    bright_status_lbl.set_halign(Align::Start);
    bright_status_lbl.set_xalign(0.0);

    display_card.append(
        SettingRow::new(
            guide,
            "Screen Brightness",
            "Adjust built-in display brightness.",
            "",
            None,
            &bright_ctrl,
        )
        .widget(),
    );
    display_card.append(&bright_status_lbl);
    display_card.append(&make_divider());

    {
        let g_c = bright_guard.clone();
        let sc_c = bright_scale.clone();
        let pl_c = bright_pct_lbl.clone();
        let st_c = bright_status_lbl.clone();
        state::spawn_bg(query_brightness, move |st| {
            if st.available {
                g_c.set(true);
                sc_c.set_value(st.percent as f64);
                sc_c.set_sensitive(true);
                pl_c.set_text(&format!("{}%", st.percent));
                st_c.set_visible(false);
                g_c.set(false);
            } else {
                st_c.set_text("Unavailable on this display or virtual machine.");
                st_c.set_visible(true);
            }
        });
    }

    {
        let g_c = bright_guard.clone();
        let pl_c = bright_pct_lbl.clone();
        let b_gen = Rc::new(Cell::new(0u64));
        let t_c = toast.clone();
        bright_scale.connect_value_changed(move |sc| {
            if g_c.get() {
                return;
            }
            let pct = sc.value().round().clamp(5.0, 100.0) as u32;
            pl_c.set_text(&format!("{}%", pct));
            let next = b_gen.get().wrapping_add(1);
            b_gen.set(next);
            let gen_c = b_gen.clone();
            let t_done = t_c.clone();
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if gen_c.get() != next {
                    return;
                }
                state::spawn_bg(
                    move || {
                        let arg = format!("{}%", pct);
                        Command::new("brightnessctl")
                            .args(["set", &arg])
                            .output()
                            .map(|o| o.status.success())
                            .unwrap_or(false)
                    },
                    move |ok| {
                        if !ok {
                            t_done.show_error("Could not change screen brightness.");
                        }
                    },
                );
            });
        });
    }

    // Power Profiles
    let prof_row = GtkBox::new(Orientation::Horizontal, 6);
    prof_row.set_valign(Align::Center);
    let prof_btns: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let prof_status_lbl = Label::new(Some("Checking power profiles…"));
    prof_status_lbl.add_css_class("setting-subtitle");
    prof_status_lbl.set_halign(Align::Start);
    prof_status_lbl.set_xalign(0.0);

    for &(id, label) in &[
        ("power-saver", "Saver"),
        ("balanced", "Balanced"),
        ("performance", "Performance"),
    ] {
        let btn = Button::with_label(label);
        btn.add_css_class("pill-btn");
        btn.set_sensitive(false);

        let btns_c = prof_btns.clone();
        let t_c = toast.clone();
        btn.connect_clicked(move |_| {
            for &(bid, ref b) in btns_c.borrow().iter() {
                set_css_flag(b, "selected", bid == id);
            }
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("powerprofilesctl")
                        .args(["set", id])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not switch power profile.");
                    }
                },
            );
        });

        prof_row.append(&btn);
        prof_btns.borrow_mut().push((id, btn));
    }

    display_card.append(
        SettingRow::stacked(
            guide,
            "Power Profiles",
            "Balance speed, fan noise, and battery life.",
            "",
            &prof_row,
        )
        .widget(),
    );
    display_card.append(&prof_status_lbl);
    body.append(&display_card);

    {
        let btns_c = prof_btns.clone();
        let st_c = prof_status_lbl.clone();
        state::spawn_bg(query_power_profile, move |st| {
            if st.available {
                st_c.set_visible(false);
                for &(bid, ref b) in btns_c.borrow().iter() {
                    b.set_sensitive(true);
                    set_css_flag(b, "selected", bid == st.active);
                }
            } else {
                st_c.set_text("Power profiles are unavailable on this hardware.");
                st_c.set_visible(true);
            }
        });
    }

    // ── Collapsible Advanced Expander: Eye Comfort & Battery Health ──────────
    let (adv_exp, adv_body) = make_advanced_expander("Advanced");

    let night_guard = Rc::new(Cell::new(false));
    let night_sw = Switch::new();
    night_sw.set_sensitive(false);
    let night_status_lbl = Label::new(Some("Checking Night Light…"));
    night_status_lbl.add_css_class("setting-subtitle");
    night_status_lbl.set_halign(Align::Start);
    night_status_lbl.set_xalign(0.0);

    adv_body.append(
        SettingRow::new(
            guide,
            "Night Light",
            "Warm screen colors in the evening to ease eye strain.",
            "",
            None,
            &night_sw,
        )
        .widget(),
    );
    adv_body.append(&night_status_lbl);
    adv_body.append(&make_divider());

    {
        let g_c = night_guard.clone();
        let sw_c = night_sw.clone();
        let st_c = night_status_lbl.clone();
        state::spawn_bg(query_night_light, move |st| {
            if st.installed {
                g_c.set(true);
                sw_c.set_active(st.running);
                sw_c.set_state(st.running);
                sw_c.set_sensitive(true);
                st_c.set_visible(false);
                g_c.set(false);
            } else {
                st_c.set_text("Night Light is not installed on this device.");
                st_c.set_visible(true);
            }
        });
    }

    {
        let g_c = night_guard.clone();
        let t_c = toast.clone();
        night_sw.connect_state_set(move |sw, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let sw_done = sw.clone();
            let g_done = g_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    if active {
                        Command::new("wlsunset")
                            .args(["-t", "3800", "-T", "4500"])
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .is_ok()
                    } else {
                        Command::new("pkill")
                            .args(["-x", "wlsunset"])
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status()
                            .is_ok()
                    }
                },
                move |ok| {
                    if ok {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                    } else {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        t_done.show_error("Could not toggle Night Light.");
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    let eye_sw = Switch::new();
    eye_sw.set_active(state::load_appearance_config().eye_break_reminder);
    {
        let t_c = toast.clone();
        eye_sw.connect_state_set(move |_, active| {
            let mut cfg = state::load_appearance_config();
            cfg.eye_break_reminder = active;
            if let Err(err) = state::save_appearance_config(&cfg) {
                t_c.show_error(&err);
            }
            glib::Propagation::Proceed
        });
    }
    adv_body.append(
        SettingRow::new(
            guide,
            "Eye-Break Reminder",
            "Gentle reminder every 45 minutes to rest your eyes.",
            "",
            None,
            &eye_sw,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    let bat_path_slot: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let bat_guard = Rc::new(Cell::new(false));
    let bat_sw = Switch::new();
    bat_sw.set_sensitive(false);
    let bat_status_lbl = Label::new(Some("Checking battery health support…"));
    bat_status_lbl.add_css_class("setting-subtitle");
    bat_status_lbl.set_halign(Align::Start);
    bat_status_lbl.set_xalign(0.0);

    adv_body.append(
        SettingRow::new(
            guide,
            "Preserve Battery Health (80%)",
            "Cap charging at 80% on supported laptops to extend battery life.",
            "",
            None,
            &bat_sw,
        )
        .widget(),
    );
    adv_body.append(&bat_status_lbl);

    {
        let p_slot = bat_path_slot.clone();
        let g_c = bat_guard.clone();
        let sw_c = bat_sw.clone();
        let st_c = bat_status_lbl.clone();
        state::spawn_bg(query_battery_limit, move |st| match st.path {
            Some(path) => {
                *p_slot.borrow_mut() = Some(path);
                g_c.set(true);
                sw_c.set_active(st.limit_enabled);
                sw_c.set_state(st.limit_enabled);
                sw_c.set_sensitive(true);
                st_c.set_visible(false);
                g_c.set(false);
            }
            None => {
                st_c.set_text("Not supported on this device or virtual machine.");
                st_c.set_visible(true);
            }
        });
    }

    {
        let p_slot = bat_path_slot.clone();
        let g_c = bat_guard.clone();
        let t_c = toast.clone();
        bat_sw.connect_state_set(move |sw, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let Some(path) = p_slot.borrow().clone() else {
                return glib::Propagation::Stop;
            };
            let target_val = if active { "80" } else { "100" };
            let sw_done = sw.clone();
            let g_done = g_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    if fs::write(&path, format!("{}\n", target_val)).is_ok() {
                        return true;
                    }
                    let cmd = format!("echo {} > '{}'", target_val, path.display());
                    Command::new("pkexec")
                        .args(["sh", "-c", &cmd])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if ok {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                    } else {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        t_done.show_error("Could not update battery charge limit.");
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    body.append(&adv_exp);
    scroll.set_child(Some(&body));
    scroll
}
