use crate::theme;
use eframe::egui;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone)]
pub struct NetConnItem {
    pub pid: u32,
    pub proc_name: String,
    pub local_port: String,
    pub remote: String,
}

pub struct NetMonitorState {
    pub ping_result: Arc<Mutex<String>>,
    pub ping_loading: Arc<Mutex<bool>>,
    pub active_conns: Arc<Mutex<Vec<NetConnItem>>>,
    pub conns_loading: Arc<Mutex<bool>>,
    pub filter: String,
    pub loaded: bool,
}

impl Default for NetMonitorState {
    fn default() -> Self {
        Self {
            ping_result: Arc::new(Mutex::new("Нажмите «Проверить пинг»".to_string())),
            ping_loading: Arc::new(Mutex::new(false)),
            active_conns: Arc::new(Mutex::new(Vec::new())),
            conns_loading: Arc::new(Mutex::new(false)),
            filter: String::new(),
            loaded: false,
        }
    }
}

fn spawn_fetch_connections(
    conns_arc: Arc<Mutex<Vec<NetConnItem>>>,
    loading_arc: Arc<Mutex<bool>>,
    ctx: egui::Context,
) {
    if let Ok(mut l) = loading_arc.lock() {
        if *l {
            return;
        }
        *l = true;
    }

    thread::spawn(move || {
        let script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $procs = @{}; Get-Process | ForEach-Object { $procs[$_.Id] = $_.Name }; Get-NetTCPConnection -State Established -ErrorAction SilentlyContinue | Select-Object -First 35 | ForEach-Object { $p = $procs[[int]$_.OwningProcess]; if (-not $p) { $p = 'System' }; \"$($_.OwningProcess)|$p|$($_.LocalPort)|$($_.RemoteAddress):$($_.RemotePort)\" }";
        let mut res = Vec::new();
        if let Ok(out) = Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-NoLogo", "-NonInteractive", "-Command", script])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let parts: Vec<&str> = line.trim().split('|').collect();
                if parts.len() == 4 {
                    let pid = parts[0].parse::<u32>().unwrap_or(0);
                    res.push(NetConnItem {
                        pid,
                        proc_name: parts[1].to_string(),
                        local_port: parts[2].to_string(),
                        remote: parts[3].to_string(),
                    });
                }
            }
        }
        if let Ok(mut c) = conns_arc.lock() {
            *c = res;
        }
        if let Ok(mut l) = loading_arc.lock() {
            *l = false;
        }
        ctx.request_repaint();
    });
}

fn spawn_measure_ping(
    ping_arc: Arc<Mutex<String>>,
    loading_arc: Arc<Mutex<bool>>,
    ctx: egui::Context,
) {
    if let Ok(mut l) = loading_arc.lock() {
        if *l {
            return;
        }
        *l = true;
    }

    thread::spawn(move || {
        let script = "$t = Test-Connection -ComputerName 1.1.1.1 -Count 2 -ErrorAction SilentlyContinue; if ($t) { $avg = [math]::Round(($t | Measure-Object -Property ResponseTime -Average).Average); \"Cloudflare (1.1.1.1): ${avg} мс\" } else { \"Нет ответа от 1.1.1.1\" }";
        let mut result_str = "Ошибка замера пинга".to_string();
        if let Ok(out) = Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-NoLogo", "-NonInteractive", "-Command", script])
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                result_str = s;
            }
        }
        if let Ok(mut p) = ping_arc.lock() {
            *p = result_str;
        }
        if let Ok(mut l) = loading_arc.lock() {
            *l = false;
        }
        ctx.request_repaint();
    });
}

pub fn render_net_monitor_tab(
    ui: &mut egui::Ui,
    is_pro: bool,
    state: &mut NetMonitorState,
    show_activate_window: &mut bool,
    cmd_to_run: &mut Option<(String, String)>,
) {
    let pal = theme::get_palette(if ui.visuals().dark_mode { 0 } else { 5 }, 0);
    let rounding = 8.0;

    if !state.loaded {
        state.loaded = true;
        spawn_fetch_connections(
            Arc::clone(&state.active_conns),
            Arc::clone(&state.conns_loading),
            ui.ctx().clone(),
        );
    }

    let is_ping_busy = state.ping_loading.lock().map(|l| *l).unwrap_or(false);
    let is_conns_busy = state.conns_loading.lock().map(|l| *l).unwrap_or(false);
    let ping_text = state.ping_result.lock().map(|p| p.clone()).unwrap_or_default();
    let conns_snapshot = state.active_conns.lock().map(|c| c.clone()).unwrap_or_default();

    egui::ScrollArea::vertical().show(ui, |ui| {
        // --- 1. ДИАГНОСТИКА ЗАДЕРЖКИ И БЫСТРЫЕ СЕТЕВЫЕ ТВИКИ ---
        theme::card(ui, &pal, rounding, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("◈ Диагностика соединения и пинг").strong().size(15.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_ping_busy {
                        ui.spinner();
                        ui.label(egui::RichText::new("Замер пинга...").color(pal.text_secondary));
                    } else {
                        let color = if ping_text.contains("мс") {
                            egui::Color32::LIGHT_GREEN
                        } else {
                            pal.text_secondary
                        };
                        ui.colored_label(color, &ping_text);
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let ping_btn = egui::Button::new(
                    egui::RichText::new("⚡ Проверить пинг (1.1.1.1)")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(pal.accent)
                .rounding(egui::Rounding::same(rounding));

                if ui.add_enabled(!is_ping_busy, ping_btn).clicked() {
                    spawn_measure_ping(
                        Arc::clone(&state.ping_result),
                        Arc::clone(&state.ping_loading),
                        ui.ctx().clone(),
                    );
                }

                if ui.button("✦ Очистить кэш DNS").clicked() {
                    *cmd_to_run = Some((
                        "Очистка DNS-кэша".to_string(),
                        "Clear-DnsClientCache; Write-Output 'Кэш DNS успешно очищен.'".to_string(),
                    ));
                }

                if ui.button("◈ Игровой DNS Cloudflare (1.1.1.1)").clicked() {
                    if is_pro {
                        let s = "Get-NetAdapter | Where-Object {$_.Status -eq 'Up'} | Set-DnsClientServerAddress -ServerAddresses ('1.1.1.1','1.0.0.1') -ErrorAction SilentlyContinue; Clear-DnsClientCache; Write-Output 'Установлен DNS 1.1.1.1!'";
                        *cmd_to_run = Some(("Установка DNS Cloudflare".to_string(), s.to_string()));
                    } else {
                        *show_activate_window = true;
                    }
                }

                if ui.button("↻ Сбросить стек TCP/IP").clicked() {
                    if is_pro {
                        let s = "netsh int ip reset | Out-Null; netsh winsock reset | Out-Null; Write-Output 'Сетевой стек сброшен (требуется перезагрузка).'";
                        *cmd_to_run = Some(("Сброс TCP/IP и Winsock".to_string(), s.to_string()));
                    } else {
                        *show_activate_window = true;
                    }
                }
            });
        });

        ui.add_space(10.0);

        // --- 2. АКТИВНЫЕ СЕТЕВЫЕ ПОДКЛЮЧЕНИЯ ПРОЦЕССОВ ---
        theme::card(ui, &pal, rounding, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("⌕ Активные внешние подключения (TCP)").strong().size(15.0));
                if is_conns_busy {
                    ui.spinner();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!is_conns_busy, egui::Button::new("↻ Обновить")).clicked() {
                        spawn_fetch_connections(
                            Arc::clone(&state.active_conns),
                            Arc::clone(&state.conns_loading),
                            ui.ctx().clone(),
                        );
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut state.filter)
                            .desired_width(180.0)
                            .hint_text("Фильтр процесса или IP..."),
                    );
                });
            });
            ui.add_space(6.0);

            let flt = state.filter.to_lowercase();
            let mut need_refresh_after_kill = false;

            if conns_snapshot.is_empty() && !is_conns_busy {
                ui.label(egui::RichText::new("Активных внешних TCP-соединений не обнаружено.").color(pal.text_secondary));
            } else {
                for (i, item) in conns_snapshot.iter().enumerate() {
                    if !flt.is_empty()
                        && !item.proc_name.to_lowercase().contains(&flt)
                        && !item.remote.to_lowercase().contains(&flt)
                    {
                        continue;
                    }

                    let row_bg = if i % 2 == 0 { pal.bg_panel } else { egui::Color32::TRANSPARENT };
                    egui::Frame::none()
                        .fill(row_bg)
                        .rounding(6.0)
                        .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
ui.horizontal(|ui| {
ui.colored_label(egui::Color32::LIGHT_GREEN, "◉");
ui.label(egui::RichText::new(&item.proc_name).strong());
ui.label(
egui::RichText::new(format!("(PID: {}) :{}", item.pid, item.local_port))
.color(pal.text_secondary)
.small()
.monospace(),
);
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if item.pid > 4 {
let kill_btn = egui::Button::new(
egui::RichText::new("✕ Закрыть").small().color(egui::Color32::from_rgb(248, 113, 113)),
)
.fill(egui::Color32::from_rgba_unmultiplied(239, 68, 68, 22))
.stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(239, 68, 68)));
if ui.add(kill_btn).clicked() {
*cmd_to_run = Some((
format!("Завершение процесса {} (PID: {})", item.proc_name, item.pid),
format!("Stop-Process -Id {} -Force -ErrorAction SilentlyContinue; Write-Output 'Процесс {} завершён.'", item.pid, item.proc_name),
));
need_refresh_after_kill = true;
}
}
if ui.small_button("❐ IP").on_hover_text("Копировать адрес").clicked() {
ui.output_mut(|o| o.copied_text = item.remote.clone());
}
ui.label(egui::RichText::new(&item.remote).monospace().color(pal.accent));
});
});
});
}
}
if need_refresh_after_kill {
spawn_fetch_connections(
Arc::clone(&state.active_conns),
Arc::clone(&state.conns_loading),
ui.ctx().clone(),
);
}
});
});
}