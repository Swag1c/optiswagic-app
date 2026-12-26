#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod gaming_debloat;
mod hardware;
mod license;
mod net_monitor;
mod software;
mod theme;

use crate::hardware::{fetch_startup_items, StartupItem};
use commands::{get_all_commands, PsCommandItem};
use eframe::egui;
use hardware::{
    check_internet_connection, detect_drivers, detect_gpus, detect_ram_speed, detect_temp_blocks,
    detect_wireless_modules, fetch_pnp_devices, get_disks_info, open_device_properties,
    DriverItem, PnpDeviceItem, TempBlocks,
};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::System;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    GamingDebloat,
    NetMonitor,
    Specs,
    Commands,
    Antivirus,
    SoftwareLinks,
    DesktopCleanup,
}

struct AppSettings {
    theme_idx: usize,
    font_size: f32,
    ui_scale: f32,
    rounding: f32,
    accent_idx: usize,
    compact_mode: bool,
    dry_run: bool,
    refresh_interval_sec: u64,
    auto_open_logs: bool,
}

struct FastScanResult {
    gpu_names: Vec<String>,
    ram_speed_mhz: String,
    temp_blocks: TempBlocks,
    wifi_status: String,
    bt_status: String,
    net_status: String,
    logs: Vec<String>,
}

struct HeavyScanResult {
    pnp_devices: Vec<PnpDeviceItem>,
    installed_drivers: Vec<DriverItem>,
    logs: Vec<String>,
}

struct PcOptimizerApp {
    current_tab: Tab,
    prev_tab: Tab,
    tab_anim_start: Instant,
    last_lic_check: Instant,
    minimize_to_tray: bool,
    sidebar_open: bool,
    is_hidden_in_tray: bool,
    _tray_icon: Option<TrayState>,
    sys: System,
    last_refresh: Instant,
    last_theme_sig: u64,
    os_name: String,
    cpu_brand: String,
    cpu_cores: usize,
    gpu_names: Vec<String>,
    ram_speed_mhz: String,
    total_ram_gb: f64,
    used_ram_gb: f64,
    ram_history: Vec<f32>,
    disks_info: Vec<(String, f64, f64, String)>,
    temp_blocks: TempBlocks,
    wifi_status: String,
    bt_status: String,
    pnp_devices: Vec<PnpDeviceItem>,
    device_filter: String,
    driver_filter: String,
    cmd_filter: String,
    soft_filter: String,
    soft_category: String,
    log_filter: String,
    cmd_category: String,
    winget_selected: [bool; 1500],
    gd_state: gaming_debloat::GamingDebloatState,
    net_mon_state: net_monitor::NetMonitorState,
    commands: Vec<PsCommandItem>,
    logs: Vec<String>,
    async_logs: Arc<Mutex<Vec<String>>>,
    show_logs_window: bool,
    show_settings_window: bool,
    show_disks_window: bool,
    show_net_drivers_window: bool,
    show_devices_window: bool,
    show_startup_window: bool,
    startup_items: Vec<StartupItem>,
    startup_filter: String,
    net_status: String,
    installed_drivers: Vec<DriverItem>,
    settings: AppSettings,
    fast_bg_result: Arc<Mutex<Option<FastScanResult>>>,
    heavy_bg_result: Arc<Mutex<Option<HeavyScanResult>>>,
    is_scanning: bool,
    hwid: String,
    key_input: String,
    is_pro: bool,
    pro_expire_info: String,
    pro_anim_start: Option<Instant>,
    show_activate_window: bool,
    show_promo_window: bool,
    activation_msg: String,
}

impl PcOptimizerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_custom_fonts(&cc.egui_ctx);

        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();

        let os_name = format!(
            "{} (Сборка {})",
            System::name().unwrap_or_else(|| "Windows".to_string()),
            System::os_version().unwrap_or_else(|| "Неизвестно".to_string())
        );

        let cpu_brand = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_else(|| "Определение...".to_string());

        let cpu_cores = sys.cpus().len();
        let total_ram_gb = sys.total_memory() as f64 / 1_073_741_824.0;
        let used_ram_gb = sys.used_memory() as f64 / 1_073_741_824.0;
        let disks_info = get_disks_info();

        let hwid = license::get_hardware_id();
        let saved_key = license::load_saved_key();
        let lic_status = license::check_license(&hwid, &saved_key);
        let is_pro = lic_status.is_some();
        let pro_expire_info = lic_status.unwrap_or_default();

        let fast_bg_result = Arc::new(Mutex::new(None));
        let fast_clone = Arc::clone(&fast_bg_result);
        let ctx_fast = cc.egui_ctx.clone();

        thread::spawn(move || {
            let t_gpu = thread::spawn(|| {
                let mut l = Vec::new();
                (detect_gpus(&mut l), l)
            });
            let t_ram = thread::spawn(|| {
                let mut l = Vec::new();
                (detect_ram_speed(&mut l), l)
            });
            let t_temp = thread::spawn(|| {
                let mut l = Vec::new();
                (detect_temp_blocks(&mut l), l)
            });
            let t_wifi = thread::spawn(|| {
                let mut l = Vec::new();
                (detect_wireless_modules(&mut l), l)
            });
            let t_net = thread::spawn(|| {
                let mut l = Vec::new();
                (check_internet_connection(&mut l), l)
            });

            let (gpu_names, l1) = t_gpu.join().unwrap_or((vec!["Ошибка".into()], vec![]));
            let (ram_speed_mhz, l2) = t_ram.join().unwrap_or(("Ошибка".into(), vec![]));
            let (temp_blocks, l3) = t_temp.join().unwrap_or((
                TempBlocks {
                    cpu_board: "-".into(),
                    gpu: "-".into(),
                    disks: "-".into(),
                },
                vec![],
            ));
            let ((wifi_status, bt_status), l4) =
                t_wifi.join().unwrap_or((("-".into(), "-".into()), vec![]));
            let (net_status, l5) = t_net.join().unwrap_or(("-".into(), vec![]));

            let mut logs = Vec::new();
            for l in [l1, l2, l3, l4, l5] {
                logs.extend(l);
            }
            logs.push("[Фон] Основные характеристики загружены.".to_string());

            if let Ok(mut lock) = fast_clone.lock() {
                *lock = Some(FastScanResult {
                    gpu_names,
                    ram_speed_mhz,
                    temp_blocks,
                    wifi_status,
                    bt_status,
                    net_status,
                    logs,
                });
            }
            ctx_fast.request_repaint();
        });

        let heavy_bg_result = Arc::new(Mutex::new(None));
        let heavy_clone = Arc::clone(&heavy_bg_result);
        let ctx_heavy = cc.egui_ctx.clone();

        let _ = (heavy_clone, ctx_heavy); thread::spawn(|| { let _ = Command::new("powershell").creation_flags(CREATE_NO_WINDOW).args(["-NoProfile", "-NoLogo", "-NonInteractive", "-Command", "exit"]).output(); });
        // Ленивая загрузка устройств и драйверов при открытии окон для мгновенного запуска программы

        Self {
            current_tab: Tab::Specs,
            prev_tab: Tab::Specs,
            tab_anim_start: Instant::now(),
            last_lic_check: Instant::now(),
            minimize_to_tray: true,
            sidebar_open: true,
            is_hidden_in_tray: false,
            _tray_icon: create_tray_icon(cc.egui_ctx.clone()),
            sys,
            last_refresh: Instant::now(),
            last_theme_sig: 0,
            os_name,
            cpu_brand,
            cpu_cores,
            gpu_names: vec!["… Сканирование видеокарты...".to_string()],
            ram_speed_mhz: "… Чтение частоты...".to_string(),
            total_ram_gb,
            used_ram_gb,
            ram_history: vec![(used_ram_gb / total_ram_gb.max(1.0)) as f32; 32],
            disks_info,
            temp_blocks: TempBlocks {
                cpu_board: "… Замер...".to_string(),
                gpu: "… Замер...".to_string(),
                disks: "… Замер...".to_string(),
            },
            wifi_status: "… Проверка...".to_string(),
            bt_status: "… Проверка...".to_string(),
            pnp_devices: Vec::new(),
            device_filter: String::new(),
            driver_filter: String::new(),
            cmd_filter: String::new(),
            soft_filter: String::new(),
            soft_category: "Все".to_string(),
            log_filter: String::new(),
            cmd_category: "Все".to_string(),
            winget_selected: [false; 1500],
            gd_state: gaming_debloat::GamingDebloatState::default(),
            net_mon_state: net_monitor::NetMonitorState::default(),
            commands: get_all_commands(),
            logs: vec!["[Система] Мгновенный запуск выполнен.".to_string()],
            async_logs: Arc::new(Mutex::new(Vec::new())),
            show_logs_window: false,
            show_settings_window: false,
            show_disks_window: false,
            show_net_drivers_window: false,
            show_devices_window: false,
            show_startup_window: false,
            startup_items: Vec::new(),
            startup_filter: String::new(),
            net_status: "… Проверка пинга...".to_string(),
            installed_drivers: Vec::new(),
            settings: AppSettings {
                theme_idx: 0,
                font_size: 14.0,
                ui_scale: 1.0,
rounding: 8.0,
accent_idx: 0,
compact_mode: false,
dry_run: false,
refresh_interval_sec: 1,
auto_open_logs: false,
},
fast_bg_result,
heavy_bg_result,
is_scanning: true,
hwid,
key_input: saved_key,
is_pro,
pro_expire_info,
pro_anim_start: None,
show_activate_window: false,
show_promo_window: !is_pro,
activation_msg: String::new(),
}
}
fn run_ps_command(&mut self, title: &str, cmd: &str) {
if self.settings.auto_open_logs {
self.show_logs_window = true;
}
if self.settings.dry_run {
self.logs.push(format!("[Тест] Симуляция: {}", cmd));
return;
}
self.logs.push(format!("[Запуск] {}...", title));
let full_cmd = format!(
"[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {}",
cmd
);
let output = Command::new("powershell")
.creation_flags(CREATE_NO_WINDOW)
.args(["-NoProfile", "-Command", &full_cmd])
.output();
match output {
Ok(out) if out.status.success() => {
let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
self.logs.push(format!("[Успех] {} завершено.", title));
if !stdout.is_empty() {
for line in stdout.lines().take(30) {
self.logs.push(format!("   {}", line));
}
}
}
Ok(out) => {
let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
self.logs.push(format!("[Ошибка] {}: {}", title, err));
}
Err(e) => {
self.logs.push(format!("[Ошибка] Сбой PowerShell: {}", e));
}
}
}
fn run_visible_installer(&mut self, title: &str, ps_script: &str) {
if self.settings.auto_open_logs {
self.show_logs_window = true;
}
if self.settings.dry_run {
self.logs.push(format!("[Тест] Симуляция: {}", title));
return;
}
self.logs.push(format!("[Запуск в окне] {}.", title));
        let safe_title = title.replace(39 as char, "''");
let wrapped_script = format!(
"$Host.UI.RawUI.WindowTitle = '{}'; [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {}; Write-Host '`nГотово! Окно можно закрыть.' -ForegroundColor Green; Pause",
safe_title, ps_script
);
let _ = Command::new("powershell")
.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &wrapped_script])
.spawn();
}
}
fn open_url_in_browser(url: &str) {
let full_url = if url.starts_with("http://") || url.starts_with("https://") {
url.to_string()
} else {
format!("https://{}", url)
};
let _ = Command::new("cmd")
.creation_flags(CREATE_NO_WINDOW)
.args(["/C", "start", "", &full_url])
.spawn();
}
fn handle_window_resize(ctx: &egui::Context) { if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) { return; } let screen = ctx.screen_rect(); let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return; }; let m = 6.0; let l = pos.x <= screen.left() + m; let r = pos.x >= screen.right() - m; let t = pos.y <= screen.top() + m; let b = pos.y >= screen.bottom() - m; let dir = match (l, r, t, b) { (true, _, true, _) => Some(egui::ResizeDirection::NorthWest), (_, true, true, _) => Some(egui::ResizeDirection::NorthEast), (true, _, _, true) => Some(egui::ResizeDirection::SouthWest), (_, true, _, true) => Some(egui::ResizeDirection::SouthEast), (true, _, _, _) => Some(egui::ResizeDirection::West), (_, true, _, _) => Some(egui::ResizeDirection::East), (_, _, true, _) => Some(egui::ResizeDirection::North), (_, _, _, true) => Some(egui::ResizeDirection::South), _ => None }; if let Some(d) = dir { let cur = match d { egui::ResizeDirection::North | egui::ResizeDirection::South => egui::CursorIcon::ResizeVertical, egui::ResizeDirection::East | egui::ResizeDirection::West => egui::CursorIcon::ResizeHorizontal, egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe, egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw }; ctx.set_cursor_icon(cur); if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d)); } } }
impl eframe::App for PcOptimizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        handle_window_resize(ctx);
        if self.minimize_to_tray && ctx.input(|i| i.viewport().close_requested()) {
            self.is_hidden_in_tray = true;
            trim_own_memory();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        if self.last_theme_sig == 0 {
            let title = if self.is_pro { "Optiswagic Pro" } else { "Optiswagic" };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        }

        if self.is_scanning {
            if let Ok(mut lock) = self.fast_bg_result.try_lock() {
                if let Some(res) = lock.take() {
                    self.gpu_names = res.gpu_names;
                    self.ram_speed_mhz = res.ram_speed_mhz;
                    self.temp_blocks = res.temp_blocks;
                    self.wifi_status = res.wifi_status;
                    self.bt_status = res.bt_status;
                    self.net_status = res.net_status;
                    self.logs.extend(res.logs);
                    self.is_scanning = false;
                    trim_own_memory();
                }
            }
        }

        if let Ok(mut lock) = self.heavy_bg_result.try_lock() {
            if let Some(res) = lock.take() {
                if !res.pnp_devices.is_empty() { self.pnp_devices = res.pnp_devices; }
                if !res.installed_drivers.is_empty() { self.installed_drivers = res.installed_drivers; }
                self.logs.extend(res.logs);
            }
        }

        if ctx.input(|i| i.viewport().focused.unwrap_or(false)) {
            self.is_hidden_in_tray = false;
        }

        if self.is_pro && self.last_lic_check.elapsed().as_secs() >= 5 {
            self.last_lic_check = Instant::now();
            if let Some(info) = license::check_license(&self.hwid, &self.key_input) {
                self.pro_expire_info = info;
            } else {
                self.is_pro = false;
                self.pro_expire_info = "Истекла".to_string();
                self.logs.push("[Лицензия] Срок действия подписки Pro истёк!".to_string());
            }
        }

        if let Ok(mut lock) = self.async_logs.try_lock() {
            if !lock.is_empty() {
                self.logs.extend(lock.drain(..));
            }
        }

        if self.is_hidden_in_tray {
            ctx.request_repaint_after(Duration::from_secs(15));
            return;
        }

        // fast idle
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let base_sec = self.settings.refresh_interval_sec.max(2);
        let interval = if focused {
            Duration::from_secs(base_sec)
        } else {
            Duration::from_secs(base_sec * 4)
        };

        if self.last_refresh.elapsed() >= interval {
            self.sys.refresh_memory();
            self.used_ram_gb = self.sys.used_memory() as f64 / 1_073_741_824.0;
            if self.total_ram_gb > 0.0 {
                let r = (self.used_ram_gb / self.total_ram_gb) as f32;
                self.ram_history.push(r);
                if self.ram_history.len() > 40 {
                    self.ram_history.remove(0);
                }
            }
            self.last_refresh = Instant::now();
            if self.logs.len() > 80 {
                self.logs.drain(0..30);
            }
        }
        ctx.request_repaint_after(interval);

        // Применяем тему и масштаб ТОЛЬКО при старте или изменении настроек (экономия CPU)
        let theme_sig: u64 = (self.settings.theme_idx as u64)
            | ((self.settings.compact_mode as u64) << 1)
            | ((self.settings.accent_idx as u64) << 4)
            | (((self.settings.font_size * 10.0) as u64) << 12)
            | (((self.settings.ui_scale * 100.0) as u64) << 24)
            | (((self.settings.rounding * 10.0) as u64) << 38);

        let pointer_released = !ctx.input(|i| i.pointer.primary_down());
        let pal = if self.last_theme_sig != theme_sig && pointer_released {
            self.settings.ui_scale = (self.settings.ui_scale * 20.0).round() / 20.0;
            self.last_theme_sig = theme_sig;
            ctx.set_pixels_per_point(self.settings.ui_scale);
            theme::apply_modern_theme(
                ctx,
                self.settings.theme_idx,
                self.settings.accent_idx,
                self.settings.font_size,
                self.settings.rounding,
                self.settings.compact_mode,
            )
        } else {
            theme::get_palette(self.settings.theme_idx, self.settings.accent_idx)
        };

        // --- ПРИВЕТСТВЕННОЕ ОКНО (FREE) ---
        if self.show_promo_window && !self.is_pro {
            egui::Window::new("★ Добро пожаловать в Optiswagic!")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .default_size(egui::vec2(520.0, 390.0))
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        ui.heading(
                            egui::RichText::new("Откройте полную мощь Optiswagic Pro!")
                                .color(egui::Color32::GOLD)
                                .size(20.0),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Сейчас вы используете бесплатную ознакомительную версию (Free).")
                                .color(pal.text_secondary),
                        );
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Что даёт лицензия Optiswagic Pro:").strong().size(15.0));
                    ui.add_space(4.0);
                    let commands_total = self.commands.len();
                    let software_total = software::get_software_list().len();
                    for feat in [
                        format!("✓ Все {} профессиональных команд PowerShell + 8 пресетов в 1 клик", commands_total),
                        "✓ Полное управление сетью и драйверами (автоустановка, вкл/откл)".to_string(),
                        format!("✓ Каталог из {} проверенных утилит и софта + пакетная установка Winget", software_total),
                        "✓ Расширенное управление ПК, питанием, таймером и рабочим столом".to_string(),
                        "✓ Игровой буст, очистка UWP и монитор сетевого трафика".to_string(),
                    ] {
                        ui.label(egui::RichText::new(feat).color(egui::Color32::from_rgb(134, 239, 172)));
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Ваш ID:");
                        ui.label(egui::RichText::new(&self.hwid).strong().color(egui::Color32::GOLD));
                        if ui.button("✈ Telegram (@swag1c)").clicked() {
                            ui.output_mut(|o| {
                                o.copied_text = format!("Привет! Хочу купить лицензию Optiswagic Pro. Мой ID: {}", self.hwid)
                            });
                            open_url_in_browser("t.me");
                        }
                        if ui.button("💬 Discord: Sw4g1c").clicked() {
                            ui.output_mut(|o| o.copied_text = "Sw4g1c".to_string());
                        }
                    });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("★ У меня уже есть ключ").strong()).clicked() {
                            self.show_promo_window = false;
                            self.show_activate_window = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Продолжить в Free-версии").clicked() {
                                self.show_promo_window = false;
                            }
                        });
                    });
                });
        }

        // --- ОКНО: АКТИВАЦИЯ PRO ---
        if self.show_activate_window {
            let mut open = self.show_activate_window;
            egui::Window::new("★ Активация Optiswagic Pro")
                .open(&mut open)
                .default_size(egui::vec2(500.0, 350.0))
                .resizable(false)
                .show(ctx, |ui| {
                    if self.is_pro {
                        ui.colored_label(
                            egui::Color32::LIGHT_GREEN,
                            format!("✓ Активна версия Optiswagic Pro ({})", self.pro_expire_info),
                        );
                        ui.add_space(6.0);
                        ui.label(format!("Все {} команд PowerShell, управление драйверами и каталог софта полностью разблокированы.", self.commands.len()));
                    } else {
                        ui.label(egui::RichText::new("Ограничения бесплатной версии (Free):").strong());
                        ui.label("• Вкладка «Софт и Сайты» недоступна");
                        ui.label("• Вкладка «Рабочий стол» заблокирована");
                        ui.label("• Раздел «Сеть и Драйверы» заблокирован");
                        ui.label(format!("• В PowerShell доступны только первые 25 команд из {}", self.commands.len()));
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Ваш ID устройства:");
                            ui.label(egui::RichText::new(&self.hwid).strong().color(egui::Color32::GOLD));
                            if ui.button("❐ Копировать ID").clicked() {
                                ui.output_mut(|o| o.copied_text = self.hwid.clone());
                                self.activation_msg = "ID скопирован в буфер обмена!".to_string();
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("✈ Telegram: @swag1c").clicked() {
                                ui.output_mut(|o| {
                                    o.copied_text = format!("Привет! Хочу ключ для Optiswagic Pro. Мой ID: {}", self.hwid)
                                });
                                open_url_in_browser("t.me");
                                self.activation_msg = "Открыт Telegram (@swag1c), текст с вашим ID скопирован!".to_string();
                            }
                            if ui.button("💬 Discord: Sw4g1c").clicked() {
                                ui.output_mut(|o| o.copied_text = "Sw4g1c".to_string());
                                self.activation_msg = "Ник Discord «Sw4g1c» скопирован в буфер обмена!".to_string();
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Лицензионный ключ:");
ui.add(egui::TextEdit::singleline(&mut self.key_input).desired_width(210.0).char_limit(200));
if ui.button("❐ Вставить").clicked() {
if let Ok(out) = Command::new("powershell")
.creation_flags(CREATE_NO_WINDOW)
.args(["-NoProfile", "-Command", "Get-Clipboard"])
.output()
{
let clip = String::from_utf8_lossy(&out.stdout).trim().to_string();
if !clip.is_empty() {
self.key_input = clip;
}
}
}
});
ui.add_space(8.0);
if ui.button(egui::RichText::new("★ Активировать Pro").strong()).clicked() {
if let Some(exp_info) = license::check_license(&self.hwid, &self.key_input) {
self.pro_expire_info = exp_info;
self.pro_anim_start = Some(Instant::now());
self.show_activate_window = false;
self.is_pro = true;
license::save_key_to_registry(&self.key_input);
self.activation_msg = "✓ Ключ принят! Optiswagic Pro активирован.".to_string();
self.logs.push("[Лицензия] Активирована полная версия Optiswagic Pro!".to_string());
} else {
self.activation_msg = "✕ Неверный или истёкший ключ для этого ID устройства.".to_string();
}
}
if !self.activation_msg.is_empty() {
ui.add_space(6.0);
let c = if self.activation_msg.contains("✓") || self.activation_msg.contains("скопирован") {
egui::Color32::LIGHT_GREEN
} else {
egui::Color32::LIGHT_RED
};
ui.colored_label(c, &self.activation_msg);
}
}
});
self.show_activate_window = open;
}
// --- ОКНО: МЕНЕДЖЕР АВТОЗАГРУЗКИ ---
if self.show_startup_window {
let mut open = self.show_startup_window;
let mut pending_cmd: Option<(String, String)> = None;
let mut need_refresh = false;
let mut toggle_idx: Option<(usize, bool)> = None;
let mut delete_idx: Option<usize> = None;
egui::Window::new("▲ Менеджер автозагрузки Windows")
.open(&mut open)
.default_size(egui::vec2(720.0, 460.0))
.resizable(true)
.show(ctx, |ui| {
ui.horizontal(|ui| {
if ui.button("↻ Обновить список").clicked() {
need_refresh = true;
}
if ui.button("📂 Папка Автозагрузка").clicked() {
pending_cmd = Some(("Открытие папки автозагрузки".to_string(), "Start-Process shell:startup".to_string()));
}
ui.separator();
ui.label("⌕ Поиск:");
ui.text_edit_singleline(&mut self.startup_filter);
});
ui.add_space(6.0);
let flt = self.startup_filter.to_lowercase();
egui::ScrollArea::vertical().show(ui, |ui| {
if self.startup_items.is_empty() {
ui.label("Элементы автозагрузки в реестре не найдены.");
}
for (idx, item) in self.startup_items.iter().enumerate() {
if !flt.is_empty() && !item.name.to_lowercase().contains(&flt) && !item.command.to_lowercase().contains(&flt) {
continue;
}
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
if item.enabled {
ui.colored_label(egui::Color32::LIGHT_GREEN, "◉ Вкл.");
} else {
ui.colored_label(egui::Color32::from_rgb(248, 113, 113), "◉ Откл.");
}
ui.label(egui::RichText::new(&item.name).strong());
ui.label(egui::RichText::new(format!("[{}]", item.location)).color(pal.text_secondary).small());
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if ui.button("✕ Удалить").clicked() {
let cmd = format!(
"Remove-ItemProperty -Path '{}' -Name '{}' -Force -ErrorAction SilentlyContinue; Remove-ItemProperty -Path '{}' -Name '{}' -Force -ErrorAction SilentlyContinue; Write-Output 'Удалено: {}'",
item.reg_path, item.name, item.approved_path, item.name, item.name
);
pending_cmd = Some((format!("Удаление из автозагрузки: {}", item.name), cmd));
delete_idx = Some(idx);
}
if item.enabled {
if ui.button("✕ Отключить").clicked() {
let cmd = format!(
"New-Item -Path '{}' -Force | Out-Null; Set-ItemProperty -Path '{}' -Name '{}' -Value (byte[]) -Type Binary -Force; Write-Output 'Отключено: {}'",
item.approved_path, item.approved_path, item.name, item.name
);
pending_cmd = Some((format!("Отключение: {}", item.name), cmd));
toggle_idx = Some((idx, false));
}
} else if ui.button("✓ Включить").clicked() {
let cmd = format!(
"New-Item -Path '{}' -Force | Out-Null; Set-ItemProperty -Path '{}' -Name '{}' -Value (byte[]) -Type Binary -Force; Write-Output 'Включено: {}'",
item.approved_path, item.approved_path, item.name, item.name
);
pending_cmd = Some((format!("Включение: {}", item.name), cmd));
toggle_idx = Some((idx, true));
}
});
});
ui.label(egui::RichText::new(&item.command).monospace().small().color(pal.text_secondary));
});
ui.add_space(4.0);
}
});
});
if let Some((title, cmd)) = pending_cmd {
self.run_ps_command(&title, &cmd);
}
if let Some((idx, new_state)) = toggle_idx {
if let Some(it) = self.startup_items.get_mut(idx) {
it.enabled = new_state;
}
}
if let Some(idx) = delete_idx {
if idx < self.startup_items.len() {
self.startup_items.remove(idx);
}
}
if need_refresh {
self.startup_items = fetch_startup_items(&mut self.logs);
}
self.show_startup_window = open;
}
// --- ОКНО: УСТРОЙСТВА ---
if self.show_devices_window {
let mut open = self.show_devices_window;
let mut pending_cmd: Option<(String, String)> = None;
let mut reload_devices = false;
egui::Window::new("⚙ Системные устройства и сетевые адаптеры")
.open(&mut open)
.default_size(egui::vec2(640.0, 450.0))
.resizable(true)
.show(ctx, |ui| {
ui.horizontal(|ui| {
if ui.button("↻ Обновить").clicked() {
reload_devices = true;
}
if ui.button("⚡ Отключить HPET").clicked() {
pending_cmd = Some((
"Отключение HPET".to_string(),
r#"Get-PnpDevice -FriendlyName 'Высокоточный таймер событий','High precision event timer' -ErrorAction SilentlyContinue | Disable-PnpDevice -Confirm:$false"#.to_string(),
));
}
if ui.button("◈ Без энергосбережения сети").clicked() {
pending_cmd = Some((
"Отключение энергосбережения сети".to_string(),
r#"Get-NetAdapter | Disable-NetAdapterPowerManagement -ErrorAction SilentlyContinue"#.to_string(),
));
}
});
ui.add_space(6.0);
ui.horizontal(|ui| {
ui.label("⌕ Поиск:");
ui.text_edit_singleline(&mut self.device_filter);
});
ui.add_space(6.0);
let filter_lower = self.device_filter.to_lowercase();
egui::ScrollArea::vertical().show(ui, |ui| {
if self.is_scanning && self.pnp_devices.is_empty() {
ui.label("… Загрузка списка устройств в фоновом режиме...");
}
for dev in &self.pnp_devices {
if !filter_lower.is_empty() && !dev.name.to_lowercase().contains(&filter_lower) {
continue;
}
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
let is_ok = dev.status == "OK";
let color = if is_ok { egui::Color32::LIGHT_GREEN } else { egui::Color32::LIGHT_RED };
ui.colored_label(color, format!("◉ {}", dev.status));
ui.label(egui::RichText::new(format!("[{}] {}", dev.class, dev.name)).strong());
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if is_ok {
if ui.button("✕ Откл.").clicked() {
pending_cmd = Some((format!("Отключение: {}", dev.name), format!("Disable-PnpDevice -InstanceId '{}' -Confirm:$false", dev.instance_id)));
reload_devices = true;
}
} else if ui.button("✓ Вкл.").clicked() {
pending_cmd = Some((format!("Включение: {}", dev.name), format!("Enable-PnpDevice -InstanceId '{}' -Confirm:$false", dev.instance_id)));
reload_devices = true;
}
if ui.button("⚙ Свойства").clicked() {
open_device_properties(&dev.instance_id);
}
});
});
});
ui.add_space(4.0);
}
});
});
if let Some((title, cmd)) = pending_cmd {
self.run_ps_command(&title, &cmd);
}
if reload_devices {
self.pnp_devices = fetch_pnp_devices(&mut self.logs);
}
self.show_devices_window = open;
}
// --- ОКНО: ДИСКИ ---
if self.show_disks_window {
let mut open = self.show_disks_window;
let mut pending_cmd: Option<(String, String)> = None;
let mut refresh_disks = false;
egui::Window::new("▣ Оптимизация и очистка дисков")
.open(&mut open)
.default_size(egui::vec2(540.0, 380.0))
.resizable(true)
.show(ctx, |ui| {
ui.horizontal(|ui| {
if ui.button("↻ Обновить").clicked() {
refresh_disks = true;
}
if ui.button("▣ Кэш обновлений").clicked() { pending_cmd = Some(("Очистка кэша Windows Update".to_string(), r#"Stop-Service -Name wuauserv -Force -ErrorAction SilentlyContinue; Remove-Item -Path 'C:\Windows\SoftwareDistribution\Download\*' -Recurse -Force -ErrorAction SilentlyContinue; Start-Service -Name wuauserv -ErrorAction SilentlyContinue; Write-Output 'Кэш обновлений очищен!'"#.to_string())); } if ui.button("◈ WinSxS (DISM)").clicked() { pending_cmd = Some(("Очистка WinSxS".to_string(), "Dism.exe /Online /Cleanup-Image /StartComponentCleanup".to_string())); } if ui.button("✚ SMART-статус").clicked() { pending_cmd = Some(("SMART-здоровье дисков".to_string(), "Get-PhysicalDisk | Select-Object FriendlyName, MediaType, HealthStatus, OperationalStatus | Format-Table -AutoSize | Out-String".to_string())); } if ui.button("▤ Управление").clicked() { pending_cmd = Some(("Управление дисками".to_string(), "Start-Process diskmgmt.msc".to_string())); } if ui.button("✦ Очистить Temp").clicked() {
pending_cmd = Some((
"Очистка временных файлов".to_string(),
r#"Remove-Item -Path "$env:TEMP*" -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item -Path "C:\Windows\Temp*" -Recurse -Force -ErrorAction SilentlyContinue"#.to_string(),
));
}
});
ui.add_space(6.0);
egui::ScrollArea::vertical().show(ui, |ui| {
for (name, total, avail, kind) in &self.disks_info {
let used = total - avail;
let ratio = if *total > 0.0 { (used / total) as f32 } else { 0.0 };
let letter = name.chars().next().unwrap_or('C');
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.label(egui::RichText::new(format!("Диск {} [Тип: {}]", name, kind)).strong());
ui.add_space(4.0);
ui.add(egui::ProgressBar::new(ratio).fill(pal.accent).text(format!(
"Занято {:.1} ГБ из {:.1} ГБ (Свободно: {:.1} ГБ)",
used, total, avail
)));
ui.add_space(6.0);
ui.horizontal(|ui| {
if kind.contains("SSD") {
if ui.button("⚡ Выполнить TRIM (SSD)").clicked() {
pending_cmd = Some((format!("TRIM диска {}", letter), format!("Optimize-Volume -DriveLetter {} -ReTrim -Verbose", letter)));
}
} else if ui.button("⚙ Дефрагментация (HDD)").clicked() {
pending_cmd = Some((format!("Дефрагментация диска {}", letter), format!("Optimize-Volume -DriveLetter {} -Defrag -Verbose", letter)));
}
if ui.button("⌕ Проверить ошибки (CHKDSK)").clicked() {
pending_cmd = Some((format!("Проверка диска {}", letter), format!("chkdsk {}: /scan", letter)));
}
});
});
ui.add_space(6.0);
}
});
});
if refresh_disks {
self.disks_info = get_disks_info();
self.logs.push("[Диски] Информация обновлена.".to_string());
}
if let Some((title, cmd)) = pending_cmd {
self.run_ps_command(&title, &cmd);
}
self.show_disks_window = open;
}
// --- ОКНО: СЕТЬ И ДРАЙВЕРЫ ---
if self.show_net_drivers_window && self.is_pro {
let mut open = self.show_net_drivers_window;
let mut recheck_net = false;
let mut reload_drivers = false;
let mut pending_cmd: Option<(String, String)> = None;
let mut pending_installer: Option<(String, String)> = None;
egui::Window::new("◈ Сеть и управление драйверами")
.open(&mut open)
.default_size(egui::vec2(640.0, 480.0))
.resizable(true)
.show(ctx, |ui| {
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
let color = if self.net_status.contains("Онлайн") {
egui::Color32::LIGHT_GREEN
} else if self.net_status.contains("…") {
egui::Color32::YELLOW
} else {
egui::Color32::LIGHT_RED
};
ui.colored_label(color, &self.net_status);
if ui.button("↻ Пинг").clicked() {
recheck_net = true;
}
if ui.button("✦ Сбросить DNS").clicked() {
pending_cmd = Some(("Очистка DNS".to_string(), "Clear-DnsClientCache".to_string()));
}
});
ui.add_space(6.0);
if ui.button(egui::RichText::new("▲ Скачать и установить все драйверы автоматически").strong()).clicked() {
let script = r#"Write-Host 'Поиск драйверов через Windows Update...' -ForegroundColor Cyan; $Session = New-Object -ComObject Microsoft.Update.Session; $Searcher = $Session.CreateUpdateSearcher(); $Result = $Searcher.Search("IsInstalled=0 and Type='Driver'"); if ($Result.Updates.Count -eq 0) { Write-Host 'Новых драйверов не найдено.' -ForegroundColor Yellow } else { Write-Host "Найдено: $($Result.Updates.Count). Установка..." -ForegroundColor Green; $Downloader = $Session.CreateUpdateDownloader(); $Downloader.Updates = $Result.Updates; $Downloader.Download() | Out-Null; $Installer = $Session.CreateUpdateInstaller(); $Installer.Updates = $Result.Updates; $Installer.Install() | Out-Null; Write-Host 'Готово!' -ForegroundColor Green }"#;
pending_installer = Some(("Автоустановка драйверов".to_string(), script.to_string()));
}
ui.add_space(4.0);
ui.horizontal(|ui| {
if ui.button("🟢 NVIDIA App").clicked() {
pending_installer = Some(("Установка NVIDIA App".to_string(), "winget install --id Nvidia.NVIDIAApp -e --silent --accept-package-agreements --accept-source-agreements".to_string()));
}
if ui.button("🔵 Intel DSA").clicked() {
pending_installer = Some(("Установка Intel DSA".to_string(), "winget install --id Intel.IntelDriverAndSupportAssistant -e --silent --accept-package-agreements --accept-source-agreements".to_string()));
}
if ui.button("🔴 Сайт AMD").clicked() {
open_url_in_browser("amd.com");
}
});
});
ui.add_space(8.0);
ui.horizontal(|ui| {
ui.label(egui::RichText::new("Установленные драйверы").strong());
if ui.small_button("↻").clicked() {
reload_drivers = true;
}
ui.label("⌕:");
ui.text_edit_singleline(&mut self.driver_filter);
});
ui.add_space(4.0);
let flt = self.driver_filter.to_lowercase();
egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
if self.is_scanning && self.installed_drivers.is_empty() {
ui.label("… Сканирование драйверов в фоновом режиме...");
}
for drv in &self.installed_drivers {
if !flt.is_empty() && !drv.name.to_lowercase().contains(&flt) {
continue;
}
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
ui.vertical(|ui| {
ui.horizontal(|ui| { let ok = drv.status.to_lowercase().contains("актив") || drv.status == "OK"; ui.colored_label(if ok { egui::Color32::LIGHT_GREEN } else { egui::Color32::from_rgb(248, 113, 113) }, if ok { "◉ Активен" } else { "◉ Отключён" }); ui.label(egui::RichText::new(&drv.name).strong()); });
ui.label(egui::RichText::new(format!("Версия: {} | Издатель: {}", drv.version, drv.provider)).color(pal.text_secondary).small());
});
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if ui.button("✕ Откл.").clicked() {
pending_cmd = Some((format!("Отключение драйвера: {}", drv.name), format!("Disable-PnpDevice -InstanceId '{}' -Confirm:$false", drv.instance_id)));
}
if ui.button("✓ Вкл.").clicked() {
pending_cmd = Some((format!("Включение драйвера: {}", drv.name), format!("Enable-PnpDevice -InstanceId '{}' -Confirm:$false", drv.instance_id)));
}
if ui.button("⚙").clicked() {
open_device_properties(&drv.instance_id);
}
});
});
});
ui.add_space(4.0);
}
});
});
if recheck_net {
self.net_status = check_internet_connection(&mut self.logs);
}
if reload_drivers {
self.installed_drivers = detect_drivers(&mut self.logs);
}
if let Some((title, cmd)) = pending_cmd {
self.run_ps_command(&title, &cmd);
}
if let Some((title, script)) = pending_installer {
self.run_visible_installer(&title, &script);
}
self.show_net_drivers_window = open;
}
// --- ОКНО: ЛОГИ ---
if self.show_logs_window {
let mut open = self.show_logs_window;
egui::Window::new("≡ Журнал событий (Логи)")
.open(&mut open)
.default_size(egui::vec2(680.0, 440.0))
.resizable(true)
.show(ctx, |ui| {
ui.horizontal(|ui| {
if ui.button("✕ Очистить").clicked() {
self.logs.clear();
self.logs.push("[Система] Журнал очищен.".to_string());
}
if ui.button("❐ Копировать").clicked() {
ui.output_mut(|o| o.copied_text = self.logs.join("\n"));
}
ui.separator();
ui.label("⌕ Фильтр:");
ui.text_edit_singleline(&mut self.log_filter);
});
ui.add_space(6.0);
let flt = self.log_filter.to_lowercase();
egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
for (i, log) in self.logs.iter().enumerate() {
if !flt.is_empty() && !log.to_lowercase().contains(&flt) {
continue;
}
let is_output = log.starts_with("   ");
let (badge_color, text_color) = if log.contains("[Ошибка]") {
(egui::Color32::from_rgb(248, 113, 113), egui::Color32::from_rgb(254, 202, 202))
} else if log.contains("[Успех]") || log.contains("[Лицензия]") {
(egui::Color32::from_rgb(74, 222, 128), egui::Color32::from_rgb(220, 252, 231))
} else if log.contains("[Тест]") {
(egui::Color32::from_rgb(250, 204, 21), egui::Color32::from_rgb(254, 249, 195))
} else if log.contains("[Запуск") || log.contains("[Установка]") {
(egui::Color32::from_rgb(96, 165, 250), pal.text_primary)
} else if is_output {
(egui::Color32::GRAY, pal.text_secondary)
} else {
(pal.accent, pal.text_primary)
};
let row_bg = if i % 2 == 0 {
pal.bg_card
} else {
egui::Color32::TRANSPARENT
};
egui::Frame::none()
.fill(row_bg)
.inner_margin(egui::Margin::symmetric(8.0, 4.0))
.rounding(4.0)
.show(ui, |ui| {
ui.set_width(ui.available_width());
if let Some(end_bracket) = log.find(']') {
if log.starts_with('[') {
let tag = &log[..=end_bracket];
let rest = &log[end_bracket + 1..];
ui.horizontal_wrapped(|ui| {
ui.spacing_mut().item_spacing.x = 6.0;
ui.label(egui::RichText::new(tag).strong().color(badge_color).monospace());
ui.label(egui::RichText::new(rest.trim_start()).color(text_color));
});
return;
}
}
ui.label(egui::RichText::new(log).color(text_color).monospace());
});
}
});
});
self.show_logs_window = open;
}
// --- ОКНО: НАСТРОЙКИ ---
if self.show_settings_window {
let mut open = self.show_settings_window;
let mut pending_cmd: Option<(String, String)> = None;
egui::Window::new("⚙ Настройки оформления и системы")
.open(&mut open)
.default_size(egui::vec2(500.0, 450.0))
.resizable(true)
.show(ctx, |ui| {
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.label(egui::RichText::new("Тема и акценты").strong());
ui.add_space(4.0);
ui.label("Тема оформления:"); ui.horizontal_wrapped(|ui| { for (t_idx, t_name) in [(0, "OLED Чёрная"), (1, "Кибер-графит"), (2, "Полуночный синий"), (3, "Матрикс"), (4, "Синтвейв"), (5, "Светлая")] { ui.selectable_value(&mut self.settings.theme_idx, t_idx, t_name); } }); ui.add_space(4.0); ui.label("Цвет акцента:"); ui.horizontal_wrapped(|ui| { for (idx, name) in [(0, "Кибер-голубой"), (1, "Изумруд"), (2, "Неон-фиолет"), (3, "Янтарь"), (4, "Алый"), (5, "Розовый неон"), (6, "Монохром")] { ui.selectable_value(&mut self.settings.accent_idx, idx, name); } }); ui.add_space(4.0); ui.horizontal(|ui| { ui.checkbox(&mut self.settings.compact_mode, "Компактный вид"); ui.checkbox(&mut self.minimize_to_tray, "Сворачивать в трей"); });
ui.add_space(4.0); let fs_val = self.settings.font_size; ui.add(egui::Slider::new(&mut self.settings.font_size, 12.0..=18.0).step_by(0.5).show_value(false).text(format!("Шрифт: {:.1} px", fs_val)));
ui.horizontal(|ui| {
                            let sc_val = self.settings.ui_scale * 100.0; ui.add(egui::Slider::new(&mut self.settings.ui_scale, 0.85..=1.35).step_by(0.05).show_value(false).text(format!("Масштаб: {:.0}%", sc_val)));
                            for (sc, lbl) in [(0.85, "85%"), (1.0, "100%"), (1.15, "115%"), (1.30, "130%")] {
                                if ui.small_button(lbl).clicked() {
                                    self.settings.ui_scale = sc;
                                    self.last_theme_sig = 0;
                                }
                            }
                        });
let rnd_val = self.settings.rounding; ui.add(egui::Slider::new(&mut self.settings.rounding, 2.0..=14.0).step_by(1.0).show_value(false).text(format!("Скругление: {:.0} px", rnd_val)));
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.label(egui::RichText::new("Поведение и утилиты").strong());
ui.add_space(4.0);
let ref_val = self.settings.refresh_interval_sec; ui.add(egui::Slider::new(&mut self.settings.refresh_interval_sec, 1..=5).show_value(false).text(format!("Обновление ОЗУ: {} сек", ref_val)));
ui.checkbox(&mut self.settings.auto_open_logs, "Открывать логи при запуске команд");
ui.checkbox(&mut self.settings.dry_run, "Тестовый режим (Dry-Run)");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0); if ui.small_button("▤ Диспетчер задач").clicked() { pending_cmd = Some(("Диспетчер задач".to_string(), "Start-Process taskmgr.exe".to_string())); } if ui.small_button("⚙ Диспетчер устройств").clicked() { pending_cmd = Some(("Диспетчер устройств".to_string(), "Start-Process devmgmt.msc".to_string())); } if ui.small_button("≡ Реестр").clicked() { pending_cmd = Some(("Regedit".to_string(), "Start-Process regedit.exe".to_string())); } if ui.small_button("◈ Точка восстановления").clicked() { pending_cmd = Some(("Точка восстановления".to_string(), r#"Enable-ComputerRestore -Drive 'C:' -ErrorAction SilentlyContinue; Checkpoint-Computer -Description 'Optiswagic_Backup' -RestorePointType 'MODIFY_SETTINGS'"#.to_string())); } if ui.small_button("⚙ Службы").clicked() { pending_cmd = Some(("Службы Windows".to_string(), "Start-Process services.msc".to_string())); } if ui.small_button("▤ Планировщик").clicked() { pending_cmd = Some(("Планировщик задач".to_string(), "Start-Process taskschd.msc".to_string())); } if ui.small_button("▤ Монитор ресурсов").clicked() { pending_cmd = Some(("Монитор ресурсов".to_string(), "Start-Process resmon.exe".to_string())); } if ui.small_button("⚙ Панель управления").clicked() { pending_cmd = Some(("Панель управления".to_string(), "Start-Process control.exe".to_string())); } if ui.button("↻ Сброс дизайна").clicked() {
self.settings = AppSettings {
theme_idx: 0,
font_size: 14.0,
ui_scale: 1.0,
rounding: 8.0,
accent_idx: 0,
compact_mode: false,
dry_run: false,
refresh_interval_sec: 1,
auto_open_logs: false,
};
}
});
});
});
if let Some((title, cmd)) = pending_cmd {
self.run_ps_command(&title, &cmd);
}
self.show_settings_window = open;
}
// =====================================================================
// 1. ЛЕВАЯ БОКОВАЯ ПАНЕЛЬ НАВИГАЦИИ (SIDEBAR)
// =====================================================================
let sb_t = ctx.animate_bool_with_time(egui::Id::new("left_sidebar_anim"), self.sidebar_open, 0.22); if sb_t > 0.001 && sb_t < 0.999 { ctx.request_repaint(); } let sb_ease = 1.0 - (1.0 - sb_t).powi(3); let sb_width = 246.0 * sb_ease; if sb_width > 0.5 { egui::SidePanel::left("left_sidebar_v2").width_range(0.0..=246.0).exact_width(sb_width)

.resizable(false)
.frame(
egui::Frame::none()
.fill(pal.bg_panel)
.stroke(egui::Stroke::new(1.0_f32, pal.border))
.inner_margin(egui::Margin::symmetric(12.0, 12.0)),
)
    .show(ctx, |ui| {
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            // Status card pinned to the bottom of the sidebar
            egui::Frame::none()
                .fill(pal.bg_card)
                .stroke(egui::Stroke::new(1.0_f32, pal.border))
                .rounding(self.settings.rounding.max(8.0) + 4.0)
                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                .shadow(egui::epaint::Shadow {
                    offset: egui::vec2(0.0, 3.0),
                    blur: 12.0,
                    spread: 0.0,
                    color: egui::Color32::from_black_alpha(55),
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if self.is_scanning {
                            ui.spinner();
                            ui.label(egui::RichText::new("Сканирование...").small().color(pal.text_secondary));
                        } else {
                            ui.colored_label(egui::Color32::from_rgb(52, 211, 153), "●");
                            let last_msg = self.logs.last().map(|s| s.as_str()).unwrap_or("Система готова");
                            let short_msg: String = last_msg.chars().take(26).collect();
                            ui.add(egui::Label::new(egui::RichText::new(short_msg).small().color(pal.text_primary)).truncate()).on_hover_text(last_msg);
                        }
                    });
                    ui.add_space(6.0);
                    let ram_pct = if self.total_ram_gb > 0.0 {
                        (self.used_ram_gb / self.total_ram_gb * 100.0) as u32
                    } else {
                        0
                    };
                    let ram_ratio = if self.total_ram_gb > 0.0 {
                        (self.used_ram_gb / self.total_ram_gb) as f32
                    } else {
                        0.0
                    };
                    ui.label(
                        egui::RichText::new(format!("ОЗУ: {:.1} / {:.1} ГБ  •  {}%", self.used_ram_gb, self.total_ram_gb, ram_pct))
                            .small()
                            .color(pal.text_secondary),
                    );
                    ui.add_space(5.0);
                    theme::progress_bar(ui, &pal, ram_ratio, "", 8.0, 6.0);
                });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        // Логотип и статус подписки
    ui.horizontal(|ui| {
        let (logo_rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
        ui.painter().rect_filled(logo_rect, egui::Rounding::same(self.settings.rounding.max(6.0) + 5.0), pal.accent);
        ui.painter().text(logo_rect.center(), egui::Align2::CENTER_CENTER, "⚡", egui::FontId::proportional(19.0), theme::readable_on(pal.accent));
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("OPTISWAGIC").strong().size(18.5).color(pal.text_primary));
            ui.label(egui::RichText::new("PC OPTIMIZER").size(10.0).strong().color(pal.accent));
        });
    });
ui.add_space(8.0);
if self.is_pro {
egui::Frame::none()
.fill(egui::Color32::from_rgba_unmultiplied(16, 185, 129, 26))
.stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(16, 185, 129, 150)))
.rounding(self.settings.rounding.max(6.0) + 4.0)
.inner_margin(egui::Margin::symmetric(10.0, 6.0))
.show(ui, |ui| {
ui.set_width(ui.available_width());
ui.horizontal(|ui| {
ui.label(egui::RichText::new("●").color(egui::Color32::from_rgb(52, 211, 153)).size(10.0));
ui.add(egui::Label::new(egui::RichText::new(format!("PRO активна • {}", self.pro_expire_info)).color(egui::Color32::from_rgb(110, 231, 183)).strong().small()).truncate());
});
});
} else {
if ui
.add(
egui::Button::new(
egui::RichText::new("★  Активировать PRO")
.color(egui::Color32::from_rgb(251, 191, 36))
.strong(),
)
.fill(egui::Color32::from_rgba_unmultiplied(245, 158, 11, 24))
.stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(245, 158, 11, 160)))
.rounding(self.settings.rounding.max(6.0) + 4.0)
.min_size(egui::vec2(ui.available_width(), 34.0)),
)
.clicked()
{
self.show_activate_window = true;
}
}
ui.add_space(10.0);
ui.label(egui::RichText::new("РАЗДЕЛЫ").small().strong().color(pal.text_secondary));
ui.add_space(4.0);
let nav_items = [
(Tab::Specs, "▤", "Характеристики"),
(Tab::Commands, "▸", "PowerShell"),
(Tab::GamingDebloat, "🎮", "Игровой центр"),
(Tab::NetMonitor, "◈", "Трафик и Сеть"),
(Tab::Antivirus, "◈", "Защита от вирусов"),
(Tab::SoftwareLinks, "◈", "Софт и Сайты"),
(Tab::DesktopCleanup, "▣", "Рабочий стол"),
];
for (tab, icon, label) in nav_items {
if theme::nav_button(ui, &pal, self.current_tab == tab, icon, label, self.settings.rounding) {
self.current_tab = tab;
}
ui.add_space(3.0);
}
// Нижняя часть сайдбара: статус и быстрые кнопки
ui.add_space(8.0);
                ui.label(egui::RichText::new("ИНСТРУМЕНТЫ").small().strong().color(pal.text_secondary));
                ui.add_space(4.0);

                let tile_rounding = self.settings.rounding;
                let draw_tool_tile = |ui: &mut egui::Ui, icon: &str, title: &str, active: bool| -> bool {
                    theme::tool_tile(ui, &pal, icon, title, active, tile_rounding)
                };

                ui.columns(2, |cols| {
                    cols[0].spacing_mut().item_spacing.y = 4.0;
                    cols[1].spacing_mut().item_spacing.y = 4.0;

                    if draw_tool_tile(&mut cols[0], "⚙", "Устройства", self.show_devices_window) {
                        self.show_devices_window = !self.show_devices_window;
                        if self.show_devices_window && self.pnp_devices.is_empty() {
                            let res_arc = Arc::clone(&self.heavy_bg_result);
                            let ctx_c = ctx.clone();
                            thread::spawn(move || {
                                let mut l = Vec::new();
                                let devs = fetch_pnp_devices(&mut l);
                                if let Ok(mut lock) = res_arc.lock() {
                                    *lock = Some(HeavyScanResult { pnp_devices: devs, installed_drivers: vec![], logs: l });
                                }
                                ctx_c.request_repaint();
                            });
                        }
                    }
                    let drv_icon = if self.is_pro { "◈" } else { "◈" };
                    if draw_tool_tile(&mut cols[0], drv_icon, "Драйверы", self.show_net_drivers_window) {
                        if self.is_pro {
                            self.show_net_drivers_window = !self.show_net_drivers_window;
                            if self.show_net_drivers_window && self.installed_drivers.is_empty() {
                                self.installed_drivers = detect_drivers(&mut self.logs);
                            }
                        } else {
                            self.show_activate_window = true;
                        }
                    }
                    if draw_tool_tile(&mut cols[0], "≡", "Логи", self.show_logs_window) {
                        self.show_logs_window = !self.show_logs_window;
                    }

                    if draw_tool_tile(&mut cols[1], "▲", "Автозапуск", self.show_startup_window) {
                        self.show_startup_window = !self.show_startup_window;
                        if self.show_startup_window && self.startup_items.is_empty() {
                            self.logs.push("[Фон] Загрузка автозагрузки...".to_string());
                            self.startup_items = vec![StartupItem {
                                name: "Загрузка списка...".to_string(),
                                command: "Подождите пару секунд и нажмите Обновить".to_string(),
                                location: "Фон".to_string(),
                                reg_path: String::new(),
                                approved_path: String::new(),
                                enabled: true,
                            }];
                        }
                    }
                    if draw_tool_tile(&mut cols[1], "▣", "Диски", self.show_disks_window) {
                        self.show_disks_window = !self.show_disks_window;
                    }
                    if draw_tool_tile(&mut cols[1], "⚙", "Настройки", self.show_settings_window) {
                        self.show_settings_window = !self.show_settings_window;
                    }
                });

                }); // close top_down content
        }); // close bottom_up layout
    });

        }

        egui::TopBottomPanel::top("top_header")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_panel)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border))
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                // Позволяем перетаскивать монолитное окно за верхнюю шапку
                let drag_resp = ui.interact(ui.max_rect(), egui::Id::new("window_drag_area"), egui::Sense::drag());
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.horizontal(|ui| {
                    let (page_title, page_sub) = match self.current_tab {
                        Tab::Specs => ("Системный монитор", "Датчики, железо и ресурсы в реальном времени"),
                        Tab::Commands => ("PowerShell-библиотека", "Готовые команды и пресеты оптимизации"),
                        Tab::GamingDebloat => ("Игровой центр", "Буст FPS и безопасная очистка Windows"),
                        Tab::NetMonitor => ("Сеть и трафик", "Мониторинг соединений и скорости"),
                        Tab::Antivirus => ("Безопасность", "Defender, лечение и системные проверки"),
                        Tab::SoftwareLinks => ("Каталог программ", "Приложения и установка через Winget"),
                        Tab::DesktopCleanup => ("Рабочий стол и питание", "Порядок, Проводник, таймеры и питание"),
                    };
                    let toggle_btn = egui::Button::new(egui::RichText::new("☰").size(15.0))
                        .fill(pal.bg_card)
                        .stroke(egui::Stroke::new(1.0_f32, pal.border))
                        .rounding(self.settings.rounding.max(6.0) + 3.0)
                        .min_size(egui::vec2(34.0, 32.0));
                    if ui.add(toggle_btn).on_hover_text("Скрыть / показать боковую панель").clicked() {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    ui.add_space(6.0);
                    let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                    ui.painter().rect_filled(icon_rect, egui::Rounding::same(self.settings.rounding.max(6.0) + 4.0), pal.accent_soft);
                    let tab_icon = match self.current_tab {
                        Tab::Specs => "▤",
                        Tab::Commands => "▸",
                        Tab::GamingDebloat => "🎮",
                        Tab::NetMonitor => "◈",
                        Tab::Antivirus => "◈",
                        Tab::SoftwareLinks => "◈",
                        Tab::DesktopCleanup => "▣",
                    };
                    ui.painter().text(icon_rect.center(), egui::Align2::CENTER_CENTER, tab_icon, egui::FontId::proportional(16.0), pal.accent);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(page_title).strong().size(17.0).color(pal.text_primary));
                        ui.label(egui::RichText::new(page_sub).size(11.0).color(pal.text_secondary));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_btn = egui::Button::new(egui::RichText::new("✕").size(13.0).color(egui::Color32::from_rgb(248, 113, 113)))
                            .fill(egui::Color32::from_rgba_unmultiplied(239, 68, 68, 24))
                            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(239, 68, 68, 150)))
                            .rounding(self.settings.rounding.max(6.0) + 2.0)
                            .min_size(egui::vec2(34.0, 32.0));
                        if ui.add(close_btn).on_hover_text("Закрыть приложение").clicked() {
                            self.minimize_to_tray = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        let max_btn = egui::Button::new(egui::RichText::new(if is_max { "🗗" } else { "🗖" }).size(13.0))
                            .fill(pal.bg_card)
                            .stroke(egui::Stroke::new(1.0_f32, pal.border))
                            .rounding(self.settings.rounding.max(6.0) + 2.0)
                            .min_size(egui::vec2(34.0, 32.0));
                        if ui.add(max_btn).on_hover_text("Развернуть / Восстановить").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }

                        let min_btn = egui::Button::new(egui::RichText::new("—").size(13.0))
                            .fill(pal.bg_card)
                            .stroke(egui::Stroke::new(1.0_f32, pal.border))
                            .rounding(self.settings.rounding.max(6.0) + 2.0)
                            .min_size(egui::vec2(34.0, 32.0));
                        if ui.add(min_btn).on_hover_text("Свернуть на панель задач").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        let tray_btn = egui::Button::new(egui::RichText::new("▾ В трей").size(12.0))
                            .fill(pal.bg_card)
                            .stroke(egui::Stroke::new(1.0_f32, pal.border))
                            .rounding(self.settings.rounding.max(6.0) + 2.0)
                            .min_size(egui::vec2(78.0, 32.0));
                        if ui.add(tray_btn).on_hover_text("Спрятать в системный трей").clicked() {
                            self.is_hidden_in_tray = true;
                            trim_own_memory();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        }
                        ui.add_space(4.0);
                        if self.is_scanning {
                            theme::pill(ui, &pal, "● Сканирование", pal.accent, pal.accent_soft);
                        } else {
                            theme::pill(ui, &pal, "● Онлайн", egui::Color32::from_rgb(52, 211, 153), egui::Color32::from_rgba_unmultiplied(16, 185, 129, 26));
                        }
                    });
                });
            });

        egui::CentralPanel::default()
.frame(
egui::Frame::none()
.fill(pal.bg_canvas)
.inner_margin(egui::Margin::symmetric(18.0, 14.0)),
)
.show(ctx, |ui| {
if self.current_tab != self.prev_tab {
self.prev_tab = self.current_tab;
self.tab_anim_start = Instant::now();
}
let tab_elapsed = self.tab_anim_start.elapsed().as_secs_f32();
let tab_dur = 0.08_f32;
if tab_elapsed < tab_dur {
ctx.request_repaint();
let t = (tab_elapsed / tab_dur).clamp(0.0, 1.0);
ui.add_space((1.0 - t) * 8.0);
}
match self.current_tab {
Tab::Specs => {
let mut refresh_temps_requested = false;
let mut clear_ram_requested = false;
{
let avail_h = ui.available_height();
let gap = ((avail_h - 540.0) / 5.0).clamp(8.0, 24.0);
ui.horizontal(|ui| {
ui.vertical(|ui| {
ui.label(egui::RichText::new("Обзор системы").strong().size(19.0).color(pal.text_primary));
ui.label(egui::RichText::new("Ключевые показатели оборудования и ресурсов ПК").size(12.0).color(pal.text_secondary));
});
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if ui.add(egui::Button::new(egui::RichText::new("↻  Обновить датчики").size(12.0)).fill(pal.bg_card).stroke(egui::Stroke::new(1.0_f32, pal.accent)).rounding(self.settings.rounding.max(6.0) + 4.0).min_size(egui::vec2(0.0, 30.0))).clicked() {
refresh_temps_requested = true;
}
});
});
ui.add_space(gap);
// Карточка температур
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "◈", "Датчики температуры");
ui.add_space(7.0);
ui.columns(3, |cols| {
for (idx, (icon, title, val)) in [
("◈", "Плата / CPU", &self.temp_blocks.cpu_board),
("🎮", "Видеокарта (GPU)", &self.temp_blocks.gpu),
("▣", "Накопители (SMART)", &self.temp_blocks.disks),
]
.into_iter()
.enumerate()
{
theme::stat_tile(&mut cols[idx], &pal, self.settings.rounding, icon, title, val);
}
});
});
ui.add_space(gap);
// Две колонки: CPU/ОС и GPU
ui.columns(2, |cols| {
theme::card(&mut cols[0], &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "▣", "Система и процессор");
ui.add_space(6.0);
ui.label(egui::RichText::new(&self.os_name).color(pal.text_secondary).small());
ui.add_space(2.0);
ui.add(egui::Label::new(egui::RichText::new(&self.cpu_brand).strong().size(14.0)).truncate());
ui.add_space(6.0);
ui.horizontal(|ui| {
theme::pill(ui, &pal, &format!("{} логических потоков", self.cpu_cores), pal.accent, pal.accent_soft);
});
});
theme::card(&mut cols[1], &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "🎮", "Графическая подсистема");
ui.add_space(6.0);
for gpu in &self.gpu_names {
ui.add(egui::Label::new(egui::RichText::new(gpu).strong().size(14.0)).truncate());
}
ui.add_space(6.0);
ui.add(egui::Label::new(egui::RichText::new(format!("Сеть: {}", self.net_status)).color(pal.text_secondary).small()).truncate());
});
});
ui.add_space(gap);
// Оперативная память
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
theme::section_header(ui, &pal, "⚡", "Оперативная память");
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if ui.add(egui::Button::new(egui::RichText::new("✦  Очистить кэш ОЗУ").size(12.0)).fill(pal.bg_panel).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 4.0).min_size(egui::vec2(0.0, 28.0))).clicked() {
clear_ram_requested = true;
}
});
});
ui.add_space(2.0);
ui.label(egui::RichText::new(format!("Конфигурация: {}", self.ram_speed_mhz)).color(pal.text_secondary).small());
ui.add_space(6.0);
let raw_ram_ratio = if self.total_ram_gb > 0.0 { (self.used_ram_gb / self.total_ram_gb) as f32 } else { 0.0 };
let ram_ratio = ctx.animate_value_with_time(egui::Id::new("ram_bar_anim"), raw_ram_ratio, 0.35);
let free_ram = (self.total_ram_gb - self.used_ram_gb).max(0.0);
// Мини-график истории загрузки ОЗУ
let chart_h = (44.0 + (gap - 8.0)).clamp(44.0, 60.0);
let (chart_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), chart_h), egui::Sense::hover());
ui.painter().rect(chart_rect, egui::Rounding::same(self.settings.rounding.max(6.0) + 2.0), pal.bg_panel, egui::Stroke::new(1.0_f32, pal.border));
for i in 1..4 {
let y = chart_rect.top() + chart_rect.height() * i as f32 / 4.0;
ui.painter().line_segment([egui::pos2(chart_rect.left() + 8.0, y), egui::pos2(chart_rect.right() - 8.0, y)], egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(pal.border.r(), pal.border.g(), pal.border.b(), 90)));
}
if !self.ram_history.is_empty() {
let n = self.ram_history.len();
let inner_w = (chart_rect.width() - 16.0).max(1.0);
let inner_h = (chart_rect.height() - 12.0).max(1.0);
let step = inner_w / n.max(1) as f32;
for (i, v) in self.ram_history.iter().enumerate() {
let h = ((*v).clamp(0.0, 1.0) * inner_h).max(2.0);
let x0 = chart_rect.left() + 8.0 + i as f32 * step;
let bar = egui::Rect::from_min_max(egui::pos2(x0, chart_rect.bottom() - 6.0 - h), egui::pos2(x0 + (step - 2.0).max(1.0), chart_rect.bottom() - 6.0));
ui.painter().rect_filled(bar, egui::Rounding::same(1.5), egui::Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 190));
}
}
ui.add_space(6.0);
theme::progress_bar(ui, &pal, ram_ratio, &format!("Занято: {:.2} ГБ / {:.2} ГБ ({:.0}%)  •  Свободно: {:.2} ГБ", self.used_ram_gb, self.total_ram_gb, ram_ratio * 100.0, free_ram), 22.0, self.settings.rounding);
});
ui.add_space(gap);
// Накопители и модули
ui.columns(2, |cols| {
theme::card(&mut cols[0], &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "▣", "Накопители");
ui.add_space(7.0);
if self.disks_info.is_empty() {
ui.label(egui::RichText::new("Накопители не найдены").small().color(pal.text_secondary));
}
ui.columns(3, |dcols| {
for (i, (name, total, avail, kind)) in self.disks_info.iter().enumerate() {
let used = (*total - *avail).max(0.0);
let ratio = if *total > 0.0 { (used / *total) as f32 } else { 0.0 };
let col = &mut dcols[i % 3];
col.horizontal(|ui| {
ui.add(egui::Label::new(egui::RichText::new(format!("Диск {}", name)).strong().size(12.0)).truncate());
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
theme::pill(ui, &pal, kind, pal.accent, pal.accent_soft);
});
});
col.label(egui::RichText::new(format!("{:.1} / {:.1} ГБ свободно", avail, total)).small().color(pal.text_secondary));
col.add_space(3.0);
theme::progress_bar(col, &pal, ratio, "", 6.0, 5.0);
col.add_space(5.0);
}
});
});
theme::card(&mut cols[1], &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "◈", "Беспроводные интерфейсы");
ui.add_space(7.0);
let wifi_ok = !self.wifi_status.to_lowercase().contains("не обнар") && !self.wifi_status.to_lowercase().contains("нет");
let bt_ok = !self.bt_status.to_lowercase().contains("не обнар") && !self.bt_status.to_lowercase().contains("нет");
ui.columns(2, |wcols| {
wcols[0].horizontal(|ui| {
let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
ui.painter().circle_filled(dot.center(), 4.0, if wifi_ok { egui::Color32::from_rgb(52, 211, 153) } else { pal.text_secondary });
ui.label(egui::RichText::new("Wi-Fi").strong());
});
wcols[0].add(egui::Label::new(egui::RichText::new(&self.wifi_status).color(pal.text_secondary).small()).wrap());
wcols[1].horizontal(|ui| {
let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
ui.painter().circle_filled(dot.center(), 4.0, if bt_ok { egui::Color32::from_rgb(56, 189, 248) } else { pal.text_secondary });
ui.label(egui::RichText::new("Bluetooth").strong());
});
wcols[1].add(egui::Label::new(egui::RichText::new(&self.bt_status).color(pal.text_secondary).small()).wrap());
});
});
});
}
if refresh_temps_requested {
self.logs.push("[Инфо] Температуры обновляются в фоне.".to_string());
}
if clear_ram_requested {
let clean_ram_script = r#"$code = '[DllImport("psapi.dll")] public static extern int EmptyWorkingSet(IntPtr hwProc);'; $type = Add-Type -MemberDefinition $code -Name 'MemCleaner' -Namespace 'Win32' -PassThru; Get-Process | ForEach-Object { try { $type::EmptyWorkingSet($PSItem.Handle) | Out-Null } catch {} }; [System.GC]::Collect();"#;
self.run_ps_command("Очистка кэша ОЗУ", clean_ram_script);
self.sys.refresh_memory();
self.used_ram_gb = self.sys.used_memory() as f64 / 1_073_741_824.0;
            if self.total_ram_gb > 0.0 {
                let r = (self.used_ram_gb / self.total_ram_gb) as f32;
                self.ram_history.push(r);
                if self.ram_history.len() > 40 {
                    self.ram_history.remove(0);
                }
            }
}
}
Tab::Commands => {
let mut cmd_to_run: Option<(String, String)> = None;
let mut visible_to_run: Option<(String, String)> = None;
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
theme::section_header(ui, &pal, "⚡", "Пресеты оптимизации в 1 клик");
if !self.is_pro {
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
theme::pill(ui, &pal, "★ PRO", egui::Color32::from_rgb(251, 191, 36), egui::Color32::from_rgba_unmultiplied(245, 158, 11, 26));
});
}
});
ui.add_space(8.0);
let mut clicked_preset: Option<(&str, &str)> = None;
let presets: [(&str, &str); 8] = [
("🎮 Игровой буст (Макс. FPS)", r#"New-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name 'HwSchMode' -Value 2 -PropertyType DWord -Force | Out-Null; powercfg -duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; powercfg /setactive e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; New-ItemProperty -Path 'HKCU:\System\GameConfigStore' -Name 'GameDVR_Enabled' -Value 0 -PropertyType DWord -Force | Out-Null; New-ItemProperty -Path 'HKCU:\Software\Microsoft\GameBar' -Name 'AutoGameModeEnabled' -Value 1 -PropertyType DWord -Force | Out-Null; Stop-Service -Name 'SysMain' -Force -ErrorAction SilentlyContinue; Set-Service -Name 'SysMain' -StartupType Disabled -ErrorAction SilentlyContinue; Write-Output 'Пресет [Игровой буст] применён!'"#),
("✦ Глубокая уборка ПК", r#"Remove-Item -Path "$env:TEMP*" -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item -Path "C:\Windows\Temp*" -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item -Path "C:\Windows\Prefetch*" -Force -ErrorAction SilentlyContinue; Clear-DnsClientCache; Clear-RecycleBin -Force -ErrorAction SilentlyContinue; Write-Output 'Пресет [Глубокая уборка] завершён!'"#),
("🕵 Приватность (Анти-слежка)", r#"Stop-Service -Name 'DiagTrack' -Force -ErrorAction SilentlyContinue; Set-Service -Name 'DiagTrack' -StartupType Disabled -ErrorAction SilentlyContinue; New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -Name 'Enabled' -Value 0; Write-Output 'Пресет [Приватность] применён!'"#),
("◈ Турбо-сеть и низкий пинг", r#"Get-NetAdapter | Where-Object {$PSItem.Status -eq 'Up'} | Set-DnsClientServerAddress -ServerAddresses ('1.1.1.1','1.0.0.1') -ErrorAction SilentlyContinue; Get-NetAdapter | Disable-NetAdapterPowerManagement -ErrorAction SilentlyContinue; Clear-DnsClientCache; Write-Output 'Пресет [Турбо-сеть] применён!'"#),
("⚡ Отклик и скорость меню", r#"Set-ItemProperty -Path 'HKCU:\Control Panel\Desktop' -Name 'MenuShowDelay' -Value 0; Set-ItemProperty -Path 'HKCU:\Control Panel\Desktop\WindowMetrics' -Name 'MinAnimate' -Value '0'; Write-Output 'Пресет [Быстрый отклик] применён!'"#),
("▲ Ускорение SSD и диска C", r#"Optimize-Volume -DriveLetter C -ReTrim -ErrorAction SilentlyContinue; Stop-Service -Name 'WSearch' -Force -ErrorAction SilentlyContinue; Set-Service -Name 'WSearch' -StartupType Disabled -ErrorAction SilentlyContinue; Write-Output 'Пресет [Ускорение SSD] применён!'"#),
("🔋 Энергосбережение", r#"powercfg /setactive 381b4222-f694-41f0-9685-ff5bb260df2e; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name 'EnableTransparency' -Value 0; Write-Output 'Пресет [Энергосбережение] применён!'"#),
("↻ Откат в стандарт Windows", r#"powercfg /setactive 381b4222-f694-41f0-9685-ff5bb260df2e; Get-NetAdapter | Where-Object {$PSItem.Status -eq 'Up'} | Set-DnsClientServerAddress -ResetServerAddresses -ErrorAction SilentlyContinue; Set-Service -Name 'SysMain' -StartupType Automatic -ErrorAction SilentlyContinue; Start-Service -Name 'SysMain' -ErrorAction SilentlyContinue; Write-Output 'Стандартные настройки восстановлены!'"#),
];
ui.columns(2, |cols| {
for (i, (name, script)) in presets.iter().enumerate() {
let col = &mut cols[i % 2];
let btn = egui::Button::new(egui::RichText::new(*name).size(12.5).color(pal.text_primary))
.fill(pal.bg_panel)
.stroke(egui::Stroke::new(1.0_f32, pal.border))
.rounding(self.settings.rounding.max(6.0) + 3.0)
.min_size(egui::vec2(col.available_width(), 36.0));
if col.add(btn).clicked() {
clicked_preset = Some((name, script));
}
col.add_space(6.0);
}
});
if let Some((name, script)) = clicked_preset {
if self.is_pro {
cmd_to_run = Some((name.to_string(), script.to_string()));
} else {
self.show_activate_window = true;
}
}
});
ui.add_space(8.0);
ui.horizontal(|ui| {
egui::Frame::none().fill(pal.bg_card).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 4.0).inner_margin(egui::Margin::symmetric(12.0, 7.0)).show(ui, |ui| {
ui.label(egui::RichText::new("⌕").size(15.0).color(pal.text_secondary));
ui.add(egui::TextEdit::singleline(&mut self.cmd_filter).frame(false).desired_width(300.0).hint_text("Название или описание команды..."));
if !self.cmd_filter.is_empty() && ui.button("✖").clicked() {
self.cmd_filter.clear();
}
});
});
ui.add_space(6.0);
let categories = ["Все", "Оптимизация", "Интерфейс", "Приватность", "Сеть", "Обслуживание", "Диагностика", "Безопасность", "Аудио и Видео", "Реестр и Система", "PowerShell"];
ui.horizontal_wrapped(|ui| {
for cat in categories {
let count = if cat == "Все" { self.commands.len() } else { self.commands.iter().filter(|c| c.category == cat).count() };
if theme::chip(ui, &pal, &format!("{} ({})", cat, count), self.cmd_category == cat, self.settings.rounding) {
self.cmd_category = cat.to_string();
}
}
});
ui.add_space(6.0);
let flt = self.cmd_filter.to_lowercase();
egui::ScrollArea::vertical().show(ui, |ui| {
for (idx, item) in self.commands.iter().enumerate().filter(|(_, item)| {
(self.cmd_category == "Все" || item.category == self.cmd_category)
&& (flt.is_empty() || item.title.to_lowercase().contains(&flt) || item.description.to_lowercase().contains(&flt))
}) {
let locked = !self.is_pro && idx >= 25;
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
let buttons_reserve = if locked { 190.0 } else { 240.0 };
let text_width = (ui.available_width() - buttons_reserve).max(180.0);
ui.vertical(|ui| {
ui.set_max_width(text_width);
ui.horizontal_wrapped(|ui| {
if locked {
ui.colored_label(egui::Color32::GOLD, "◈ PRO");
}
ui.add(egui::Label::new(egui::RichText::new(item.title).strong()).truncate());
theme::pill(ui, &pal, item.category, pal.accent, pal.accent_soft);
});
ui.add(egui::Label::new(egui::RichText::new(item.description).color(pal.text_secondary)).wrap());
let preview = if locked {
"◈ Команда скрыта в бесплатной версии — активируйте Optiswagic Pro".to_string()
} else {
item.command.clone()
};
ui.add(egui::Label::new(egui::RichText::new(preview).monospace().small().color(pal.text_secondary)).truncate());
});
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
let card_rounding = self.settings.rounding.max(6.0) + 2.0;
if locked {
if ui.add(egui::Button::new(egui::RichText::new("★ Разблокировать").size(12.5).color(egui::Color32::from_rgb(251, 191, 36))).fill(egui::Color32::from_rgba_unmultiplied(245, 158, 11, 24)).stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(245, 158, 11, 150))).rounding(card_rounding)).clicked() {
self.show_activate_window = true;
}
} else {
if ui.add(egui::Button::new(egui::RichText::new("▶  Выполнить").size(12.5).strong().color(theme::readable_on(pal.accent))).fill(pal.accent).stroke(egui::Stroke::new(1.0_f32, pal.accent)).rounding(card_rounding)).clicked() {
cmd_to_run = Some((item.title.to_string(), item.command.clone()));
}
if ui.add(egui::Button::new(egui::RichText::new("◉  Консоль").size(12.5)).fill(pal.bg_panel).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(card_rounding)).clicked() {
visible_to_run = Some((item.title.to_string(), item.command.clone()));
}
}
});
});
});
ui.add_space(5.0);
}
});
if let Some((title, cmd)) = cmd_to_run {
self.run_ps_command(&title, &cmd);
}
if let Some((title, cmd)) = visible_to_run {
self.run_visible_installer(&title, &cmd);
}
}
Tab::Antivirus => {
let mut av_cmd: Option<(String, String)> = None;
egui::ScrollArea::vertical().show(ui, |ui| {
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "🛡", "1. Встроенный антивирус Microsoft Defender");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("⚡ Быстрая проверка (Quick Scan)").clicked() {
av_cmd = Some(("Быстрая проверка Defender".to_string(), "Start-MpScan -ScanType QuickScan -AsJob | Out-Null; Write-Output 'Быстрая проверка Defender запущена в фоне!'".to_string()));
}
if ui.button("⌕ Полная проверка (Full Scan)").clicked() {
av_cmd = Some(("Полная проверка Defender".to_string(), "Start-MpScan -ScanType FullScan -AsJob | Out-Null; Write-Output 'Полная проверка Defender запущена в фоне!'".to_string()));
}
if ui.button("↻ Обновить базы сигнатур").clicked() {
av_cmd = Some(("Обновление баз Defender".to_string(), "Update-MpSignature; Write-Output 'Базы сигнатур обновлены.'".to_string()));
}
if ui.button("◈ Проверка до загрузки (Offline Scan)").clicked() {
av_cmd = Some(("Запуск Defender Offline".to_string(), "Start-MpWDOScan".to_string()));
}
});
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "✦", "2. Разблокировка Windows после вирусов");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("★ Разблокировать Диспетчер задач и Реестр").clicked() {
let s = r#"Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Policies\System' -Name 'DisableTaskMgr','DisableRegistryTools' -Force -ErrorAction SilentlyContinue; Remove-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' -Name 'DisableTaskMgr','DisableRegistryTools' -Force -ErrorAction SilentlyContinue; Write-Output 'Диспетчер задач и Реестр разблокированы!'"#;
av_cmd = Some(("Разблокировка TaskMgr и Regedit".to_string(), s.to_string()));
}
if ui.button("◉ Показать скрытые системные файлы").clicked() {
let s = r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name 'Hidden' -Value 1; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name 'ShowSuperHidden' -Value 1; Write-Output 'Отображение скрытых файлов включено!'"#;
av_cmd = Some(("Показ скрытых файлов".to_string(), s.to_string()));
}
if ui.button("◈ Проверить исключения Defender").clicked() {
let s = "$ex = (Get-MpPreference).ExclusionPath; if ($ex) { Write-Output ('Папки в исключениях: ' + ($ex -join ', ')) } else { Write-Output 'Подозрительных исключений папок не найдено.' }";
av_cmd = Some(("Проверка исключений Defender".to_string(), s.to_string()));
}
});
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "⚡", "3. Поиск скрытых майнеров и сетевых подключений");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("⚡ Топ-10 процессов по нагрузке CPU").clicked() {
let s = r#"Get-Process | Sort-Object CPU -Descending | Select-Object -First 10 Name, Id, @{N='RAM_MB';E={[math]::Round($PSItem.WorkingSet64/1MB,1)}}, Path | Format-Table -AutoSize | Out-String"#;
av_cmd = Some(("Топ-10 процессов по нагрузке".to_string(), s.to_string()));
}
if ui.button("▤ Сторонние задачи планировщика").clicked() {
let s = r#"Get-ScheduledTask | Where-Object { $PSItem.State -ne 'Disabled' -and PSItem.TaskPath -notlike '\Microsoft\\*' } | Select-Object TaskName, State, @{N='Action';E={PSItem.Actions.Execute}} | Format-Table -AutoSize | Out-String"#;
av_cmd = Some(("Сторонние задачи планировщика".to_string(), s.to_string()));
}
if ui.button("◈ Активные внешние соединения").clicked() {
let s = r#"Get-NetTCPConnection -State Established -ErrorAction SilentlyContinue | Select-Object -First 15 LocalPort, RemoteAddress, RemotePort, @{N='Process';E={(Get-Process -Id $PSItem.OwningProcess -ErrorAction SilentlyContinue).Name}} | Format-Table -AutoSize | Out-String"#;
av_cmd = Some(("Активные сетевые соединения".to_string(), s.to_string()));
}
});
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "≡", "4. Системные проверки, hosts и лечащие утилиты");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("≡ Проверить hosts").clicked() {
av_cmd = Some(("Проверка файла hosts".to_string(), r#"Get-Content "C:\Windows\System32\drivers\etc\hosts""#.to_string()));
}
if ui.button("✦ Сбросить hosts").clicked() {
av_cmd = Some(("Сброс файла hosts".to_string(), r##"Set-Content -Path "C:\Windows\System32\drivers\etc\hosts" -Value "# Copyright (c) 1993-2009 Microsoft Corp." -Force; Write-Output 'Файл hosts очищен.'"##.to_string()));
}
if ui.button("◈ Безопасный DNS (1.1.1.2)").clicked() {
let s = "Get-NetAdapter | Where-Object {$PSItem.Status -eq 'Up'} | Set-DnsClientServerAddress -ServerAddresses ('1.1.1.2','1.0.0.2') -ErrorAction SilentlyContinue; Clear-DnsClientCache; Write-Output 'Установлен защищённый DNS Cloudflare Malware Blocking (1.1.1.2)!'";
av_cmd = Some(("Установка защищённого DNS".to_string(), s.to_string()));
}
if ui.button("◈ Dr.Web CureIt!").clicked() {
open_url_in_browser("https://drweb.ru");
}
if ui.button("◈ Kaspersky KVRT").clicked() {
open_url_in_browser("https://kaspersky.ru");
}
});
});
});
if let Some((title, cmd)) = av_cmd {
self.run_ps_command(&title, &cmd);
}
}
Tab::SoftwareLinks => {
if !self.is_pro {
ui.vertical_centered(|ui| {
ui.add_space(70.0);
ui.horizontal(|ui| {
let pad = ((ui.available_width() - 560.0) / 2.0).max(0.0);
ui.add_space(pad);
ui.vertical(|ui| {
ui.set_max_width(560.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.add_space(8.0);
let (badge, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
ui.painter().rect_filled(badge, egui::Rounding::same(16.0), pal.accent_soft);
ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, "◈", egui::FontId::proportional(24.0), pal.accent);
ui.add_space(8.0);
ui.label(egui::RichText::new("Раздел «Софт и Сайты» доступен только в Optiswagic Pro").strong().size(18.0));
ui.add_space(6.0);
ui.label(egui::RichText::new("В бесплатной версии каталог из 1500+ программ и пакетная установка Winget заблокированы.").color(pal.text_secondary));
ui.add_space(14.0);
if ui.add(egui::Button::new(egui::RichText::new("★  Ввести лицензионный ключ").strong().color(theme::readable_on(pal.accent))).fill(pal.accent).stroke(egui::Stroke::NONE).rounding(self.settings.rounding.max(6.0) + 4.0).min_size(egui::vec2(260.0, 38.0))).clicked() {
self.show_activate_window = true;
}
ui.add_space(8.0);
});
});
});
});
return;
}
let sites = software::get_software_list();
let mut batch_script_to_run: Option<(String, String)> = None;
ui.horizontal(|ui| {
let selected_count = self.winget_selected.iter().filter(|&&x| x).count();
let btn_text = format!("↓  Установить отмеченные (Winget: {})", selected_count);
let install_fill = if selected_count > 0 { pal.accent } else { pal.bg_card };
let install_text = if selected_count > 0 { theme::readable_on(pal.accent) } else { pal.text_secondary };
let install_btn = egui::Button::new(egui::RichText::new(btn_text).strong().size(12.5).color(install_text))
.fill(install_fill)
.stroke(egui::Stroke::new(1.0_f32, if selected_count > 0 { pal.accent } else { pal.border }))
.rounding(self.settings.rounding.max(6.0) + 3.0)
.min_size(egui::vec2(0.0, 32.0));
if ui.add_enabled(selected_count > 0, install_btn).clicked() {
let mut cmds = Vec::new();
for (idx, item) in sites.iter().enumerate() {
if self.winget_selected[idx] && !item.winget_id.is_empty() {
cmds.push(format!(
"Write-Host '=== Установка: {} ===' -ForegroundColor Cyan; winget install --id {} -e --silent --accept-package-agreements --accept-source-agreements",
item.name, item.winget_id
));
}
}
batch_script_to_run = Some(("Пакетная установка программ (Winget)".to_string(), cmds.join("; ")));
}
if ui.add(egui::Button::new(egui::RichText::new("☑ Выбрать все").size(12.5)).fill(pal.bg_card).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 3.0).min_size(egui::vec2(0.0, 32.0))).clicked() {
for (idx, item) in sites.iter().enumerate() {
if !item.winget_id.is_empty() {
self.winget_selected[idx] = true;
}
}
}
if ui.add(egui::Button::new(egui::RichText::new("☐ Снять выделение").size(12.5)).fill(pal.bg_card).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 3.0).min_size(egui::vec2(0.0, 32.0))).clicked() {
self.winget_selected = [false; 1500];
}
});
ui.add_space(6.0);
ui.horizontal(|ui| {
egui::Frame::none().fill(pal.bg_card).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 4.0).inner_margin(egui::Margin::symmetric(12.0, 7.0)).show(ui, |ui| {
ui.label(egui::RichText::new("⌕").size(15.0).color(pal.text_secondary));
ui.add(egui::TextEdit::singleline(&mut self.soft_filter).frame(false).desired_width(300.0).hint_text("Название или описание..."));
if !self.soft_filter.is_empty() && ui.button("✖").clicked() {
self.soft_filter.clear();
}
});
theme::pill(ui, &pal, &format!("В базе: {} программ", sites.len()), pal.accent, pal.accent_soft);
});
ui.add_space(6.0);
let soft_cats = ["Все", "VPN и Сеть", "Браузеры и Связь", "Игры и Эмуляторы", "Железо и Драйверы", "Медиа и Графика", "Нейросети и Код", "Утилиты и Система"];
ui.horizontal_wrapped(|ui| {
for cat in soft_cats {
let count = if cat == "Все" { sites.len() } else { sites.iter().filter(|s| s.category == cat).count() };
if theme::chip(ui, &pal, &format!("{} ({})", cat, count), self.soft_category == cat, self.settings.rounding) {
self.soft_category = cat.to_string();
}
}
});
ui.add_space(6.0);
let soft_flt = self.soft_filter.to_lowercase();
let soft_cat = self.soft_category.as_str();
egui::ScrollArea::vertical().show(ui, |ui| {
for (idx, item) in sites.iter().enumerate().filter(|(_, item)| {
(soft_cat == "Все" || item.category == soft_cat)
&& (soft_flt.is_empty() || item.name.to_lowercase().contains(&soft_flt) || item.desc.to_lowercase().contains(&soft_flt))
}) {
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.horizontal(|ui| {
if !item.winget_id.is_empty() {
ui.checkbox(&mut self.winget_selected[idx], "");
} else {
ui.add_space(22.0);
}
let text_width = (ui.available_width() - 175.0).max(180.0);
ui.vertical(|ui| {
ui.set_max_width(text_width);
ui.add(egui::Label::new(egui::RichText::new(item.name).strong().size(14.5)).truncate());
ui.add(egui::Label::new(egui::RichText::new(item.desc).color(pal.text_secondary)).wrap());
ui.add_space(4.0);
ui.horizontal(|ui| {
theme::pill(ui, &pal, item.category, pal.accent, pal.accent_soft);
});
});
ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
if ui.add(egui::Button::new(egui::RichText::new("◈  Открыть сайт").size(12.5)).fill(pal.bg_panel).stroke(egui::Stroke::new(1.0_f32, pal.border)).rounding(self.settings.rounding.max(6.0) + 3.0)).clicked() {
open_url_in_browser(&item.url);
self.logs.push(format!("[Браузер] Открыт сайт: {}", item.name));
}
});
});
});
ui.add_space(4.0);
}
});
if let Some((title, script)) = batch_script_to_run {
self.run_visible_installer(&title, &script);
}
}
Tab::DesktopCleanup => {
if !self.is_pro {
ui.vertical_centered(|ui| {
ui.add_space(70.0);
ui.horizontal(|ui| {
let pad = ((ui.available_width() - 560.0) / 2.0).max(0.0);
ui.add_space(pad);
ui.vertical(|ui| {
ui.set_max_width(560.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
ui.add_space(8.0);
let (badge, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
ui.painter().rect_filled(badge, egui::Rounding::same(16.0), pal.accent_soft);
ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, "▣", egui::FontId::proportional(24.0), pal.accent);
ui.add_space(8.0);
ui.label(egui::RichText::new("Раздел «Рабочий стол» доступен только в Optiswagic Pro").strong().size(18.0));
ui.add_space(6.0);
ui.label(egui::RichText::new("В бесплатной версии управление ПК и очистка рабочего стола заблокированы.").color(pal.text_secondary));
ui.add_space(14.0);
if ui.add(egui::Button::new(egui::RichText::new("★  Ввести лицензионный ключ").strong().color(theme::readable_on(pal.accent))).fill(pal.accent).stroke(egui::Stroke::NONE).rounding(self.settings.rounding.max(6.0) + 4.0).min_size(egui::vec2(260.0, 38.0))).clicked() {
self.show_activate_window = true;
}
ui.add_space(8.0);
});
});
});
});
return;
}
let mut desk_cmd: Option<(String, String)> = None;
egui::ScrollArea::vertical().show(ui, |ui| {
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "▣", "Порядок и ярлыки на рабочем столе");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("▣ Собрать файлы в папку «Разобрать»").clicked() {
let script = r#"$d = [Environment]::GetFolderPath('Desktop'); $dst = Join-Path $d 'Разобрать_Optiswagic'; New-Item -Path \(dst -ItemType Directory -Force | Out-Null; Get-ChildItem -Path\)d | Where-Object { PSItem.Name -notin @('Разобрать_Optiswagic','Optiswagic.exe','Optiswagic_Gen.exe','fix.ps1') } | Move-Item -Destination dst -Force -ErrorAction SilentlyContinue; Write-Output "Файлы перенесены в папку: $dst""#;
desk_cmd = Some(("Сбор файлов с рабочего стола".to_string(), script.to_string()));
}
if ui.button("↩ Вернуть файлы обратно").clicked() {
let script = r#"$d = [Environment]::GetFolderPath('Desktop'); $src = Join-Path $d 'Разобрать_Optiswagic'; if (Test-Path $src) { Get-ChildItem -Path src | Move-Item -Destination d -Force -ErrorAction SilentlyContinue; Remove-Item -Path $src -Force -ErrorAction SilentlyContinue; Write-Output 'Все файлы возвращены на рабочий стол!' } else { Write-Output 'Папка Разобрать_Optiswagic не найдена.' }"#;
desk_cmd = Some(("Возврат файлов на рабочий стол".to_string(), script.to_string()));
}
if ui.button("◉ Скрыть значки").clicked() {
desk_cmd = Some(("Скрытие значков".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name 'HideIcons' -Value 1; Stop-Process -Name explorer -Force; Start-Process explorer.exe; Write-Output 'Значки скрыты.'"#.to_string()));
}
if ui.button("◉ Показать значки").clicked() {
desk_cmd = Some(("Показ значков".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name 'HideIcons' -Value 0; Stop-Process -Name explorer -Force; Start-Process explorer.exe; Write-Output 'Значки отображены.'"#.to_string()));
}
});
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "✦", "Очистка и обслуживание Проводника");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("✕ Очистить корзину").clicked() {
desk_cmd = Some(("Очистка корзины".to_string(), "Clear-RecycleBin -Force -ErrorAction SilentlyContinue; Write-Output 'Корзина очищена.'".to_string()));
}
if ui.button("↻ Перезапустить Проводник").clicked() {
desk_cmd = Some(("Перезапуск Explorer".to_string(), "Stop-Process -Name explorer -Force; Start-Process explorer.exe; Write-Output 'Проводник перезапущен.'".to_string()));
}
if ui.button("◈ Сбросить кэш иконок").clicked() {
desk_cmd = Some(("Сброс кэша иконок".to_string(), r#"Stop-Process -Name explorer -Force; Remove-Item "$env:LOCALAPPDATA\IconCache.db" -Force -ErrorAction SilentlyContinue; Start-Process explorer.exe; Write-Output 'Кэш иконок обновлён.'"#.to_string()));
}
if ui.button("▣ Перезапуск GPU-драйвера").clicked() {
let script = r#"Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class Kbd { [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo); }'; [Kbd]::keybd_event(0x5B, 0, 0, [UIntPtr]::Zero); [Kbd]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [Kbd]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero); [Kbd]::keybd_event(0x42, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [Kbd]::keybd_event(0x42, 0, 2, [UIntPtr]::Zero); [Kbd]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero); [Kbd]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero); [Kbd]::keybd_event(0x5B, 0, 2, [UIntPtr]::Zero); Write-Output 'Видеодрайвер перезапущен!'"#;
desk_cmd = Some(("Перезапуск видеодрайвера".to_string(), script.to_string()));
}
if ui.button("▸ Значок «Этот компьютер»").clicked() { desk_cmd = Some(("Этот компьютер на рабочем столе".to_string(), r#"New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel' -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -Value 0; Write-Output 'Значок включён!'"#.to_string())); } if ui.button("≡ Расширения файлов").clicked() { desk_cmd = Some(("Расширения файлов".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name 'HideFileExt' -Value 0; Write-Output 'Расширения файлов включены!'"#.to_string())); } if ui.button("☾ Тёмная тема Win").clicked() { desk_cmd = Some(("Тёмная тема Windows".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name 'AppsUseLightTheme' -Value 0; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name 'SystemUsesLightTheme' -Value 0; Write-Output 'Тёмная тема Windows включена!'"#.to_string())); } if ui.button("☼ Светлая тема Win").clicked() { desk_cmd = Some(("Светлая тема Windows".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name 'AppsUseLightTheme' -Value 1; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name 'SystemUsesLightTheme' -Value 1; Write-Output 'Светлая тема Windows включена!'"#.to_string())); } if ui.button("⌨ Откл. залипание клавиш").clicked() { desk_cmd = Some(("Отключение залипания клавиш".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Control Panel\Accessibility\StickyKeys' -Name 'Flags' -Value '506'; Write-Output 'Залипание клавиш отключено!'"#.to_string())); } if ui.button("◈ Убрать «- ярлык»").clicked() {
desk_cmd = Some(("Отключение суффикса ярлыков".to_string(), r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer' -Name 'link' -Value (byte[]); Write-Output 'Приставка - ярлык отключена.'"#.to_string()));
}
});
});
ui.add_space(8.0);
theme::card(ui, &pal, self.settings.rounding, |ui| {
theme::section_header(ui, &pal, "⚡", "Управление питанием и таймер выключения");
ui.add_space(6.0);
ui.horizontal_wrapped(|ui| {
if ui.button("↻ Перезагрузка (5 сек)").clicked() {
desk_cmd = Some(("Перезагрузка ПК".to_string(), "shutdown /r /t 5".to_string()));
}
if ui.button("⏻ Выключение (5 сек)").clicked() {
desk_cmd = Some(("Выключение ПК".to_string(), "shutdown /s /t 5".to_string()));
}
if ui.button("☾ Спящий режим").clicked() {
desk_cmd = Some(("Спящий режим".to_string(), "rundll32.exe powrprof.dll,SetSuspendState 0,1,0".to_string()));
}
if ui.button("◈ Блокировка (Win+L)").clicked() {
desk_cmd = Some(("Блокировка экрана".to_string(), "rundll32.exe user32.dll,LockWorkStation".to_string()));
}
if ui.button("⚡ Выкл. через 30 мин").clicked() {
desk_cmd = Some(("Таймер выключения 30 мин".to_string(), "shutdown /s /t 1800; Write-Output 'ПК выключится через 30 минут.'".to_string()));
}
if ui.button("⚡ Выкл. через 1 час").clicked() {
desk_cmd = Some(("Таймер выключения 1 час".to_string(), "shutdown /s /t 3600; Write-Output 'ПК выключится через 1 час.'".to_string()));
}
if ui.button("✕ Отменить таймер").clicked() {
desk_cmd = Some(("Отмена таймера выключения".to_string(), "shutdown /a; Write-Output 'Таймер отменён.'".to_string()));
}
});
});
});
if let Some((title, cmd)) = desk_cmd {
self.run_ps_command(&title, &cmd);
}
}
Tab::GamingDebloat => {
let mut gd_cmd: Option<(String, String)> = None;
let mut clean_ram_now = false;
gaming_debloat::render_gaming_and_debloat(
ui,
self.is_pro,
&mut self.gd_state,
&mut self.show_activate_window,
&mut gd_cmd,
&mut clean_ram_now,
);
if let Some((title, cmd)) = gd_cmd {
self.run_ps_command(&title, &cmd);
}
if clean_ram_now {
let clean_ram_script = r#"$code = '[DllImport("psapi.dll")] public static extern int EmptyWorkingSet(IntPtr hwProc);'; $type = Add-Type -MemberDefinition $code -Name 'MemCleaner' -Namespace 'Win32' -PassThru; Get-Process | ForEach-Object { try { $type::EmptyWorkingSet($PSItem.Handle) | Out-Null } catch {} }; [System.GC]::Collect();"#;
self.run_ps_command("Очистка ОЗУ перед игрой", clean_ram_script);
self.sys.refresh_memory();
self.used_ram_gb = self.sys.used_memory() as f64 / 1_073_741_824.0;
            if self.total_ram_gb > 0.0 {
                let r = (self.used_ram_gb / self.total_ram_gb) as f32;
                self.ram_history.push(r);
                if self.ram_history.len() > 40 {
                    self.ram_history.remove(0);
                }
            }
}
}
Tab::NetMonitor => {
let mut net_cmd: Option<(String, String)> = None;
net_monitor::render_net_monitor_tab(
ui,
self.is_pro,
&mut self.net_mon_state,
&mut self.show_activate_window,
&mut net_cmd,
);
if let Some((title, cmd)) = net_cmd {
self.run_ps_command(&title, &cmd);
}
}
}
});
// --- АНИМАЦИЯ УСПЕШНОЙ АКТИВАЦИИ PRO ---
if let Some(start_time) = self.pro_anim_start {
let elapsed = start_time.elapsed().as_secs_f32();
let duration = 3.5_f32;
if elapsed < duration {
ctx.request_repaint();
let progress = elapsed / duration;
let alpha = if progress < 0.15 {
progress / 0.15
} else if progress > 0.75 {
(1.0 - progress) / 0.25
} else {
1.0
};
let screen = ctx.screen_rect();
let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("pro_anim_overlay"));
let painter = ctx.layer_painter(layer);
painter.rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(10, 15, 25, (150.0 * alpha) as u8));
let center = screen.center();
let card_rect = egui::Rect::from_center_size(center, egui::vec2(480.0, 145.0));
painter.rect_filled(card_rect, 14.0, egui::Color32::from_rgba_unmultiplied(20, 26, 38, (248.0 * alpha) as u8));
painter.rect_stroke(card_rect, 14.0, egui::Stroke::new(2.5_f32, egui::Color32::from_rgba_unmultiplied(74, 222, 128, (255.0 * alpha) as u8)));
painter.text(egui::pos2(center.x, center.y - 26.0), egui::Align2::CENTER_CENTER, "★ OPTISWAGIC PRO АКТИВИРОВАН! ★", egui::FontId::proportional(22.0), egui::Color32::from_rgba_unmultiplied(250, 204, 21, (255.0 * alpha) as u8));
painter.text(egui::pos2(center.x, center.y + 10.0), egui::Align2::CENTER_CENTER, format!("Статус подписки: {}", self.pro_expire_info), egui::FontId::proportional(16.0), egui::Color32::from_rgba_unmultiplied(74, 222, 128, (255.0 * alpha) as u8));
painter.text(egui::pos2(center.x, center.y + 42.0), egui::Align2::CENTER_CENTER, format!("Все функции и {} команд полностью разблокированы", self.commands.len()), egui::FontId::proportional(13.0), egui::Color32::from_rgba_unmultiplied(200, 210, 225, (235.0 * alpha) as u8));
} else {
self.pro_anim_start = None;
}
}
}
}
fn setup_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(sym) = std::fs::read("C:\\Windows\\Fonts\\seguisym.ttf") {
        fonts.font_data.insert("segoe_sym".to_owned(), egui::FontData::from_owned(sym).into());
        fonts.families.entry(egui::FontFamily::Proportional).or_default().push("segoe_sym".to_owned());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push("segoe_sym".to_owned());
    }
    ctx.set_fonts(fonts);
}
#[link(name = "user32")]
extern "system" {
fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> isize;
fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
fn SetForegroundWindow(hWnd: isize) -> i32;
}
fn wake_main_window() {
unsafe {
for title in ["Optiswagic Pro\0", "Optiswagic\0"] {
let wide: Vec<u16> = title.encode_utf16().collect();
let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
if hwnd != 0 {
ShowWindow(hwnd, 9);
SetForegroundWindow(hwnd);
break;
}
}
}
}
struct TrayState {
_tray: tray_icon::TrayIcon,
}
fn create_tray_icon(ctx: egui::Context) -> Option<TrayState> {
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
let bytes = include_bytes!("../icon.png");
let img = image::load_from_memory(bytes).ok()?.into_rgba8();
let (w, h) = img.dimensions();
let icon = tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()?;
let menu = Menu::new();
let open_item = MenuItem::new("▣ Открыть Optiswagic", true, None);
let settings_item = MenuItem::new("⚙ Настройки", true, None);
let exit_item = MenuItem::new("✕ Закрыть", true, None);
let _ = menu.append(&open_item);
let _ = menu.append(&settings_item);
let _ = menu.append(&PredefinedMenuItem::separator());
let _ = menu.append(&exit_item);
let open_id = open_item.id().clone();
let settings_id = settings_item.id().clone();
let exit_id = exit_item.id().clone();
let tray = tray_icon::TrayIconBuilder::new()
.with_tooltip("Optiswagic (2x клик — открыть, ПКМ — меню)")
.with_icon(icon)
.with_menu(Box::new(menu))
.with_menu_on_left_click(false)
.build()
.ok()?;
let ctx_click = ctx.clone();
tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
if let tray_icon::TrayIconEvent::DoubleClick { button: tray_icon::MouseButton::Left, .. } = event {
wake_main_window();
ctx_click.send_viewport_cmd(egui::ViewportCommand::Visible(true));
ctx_click.request_repaint();
}
}));
let ctx_menu = ctx;
tray_icon::menu::MenuEvent::set_event_handler(Some(move |event: tray_icon::menu::MenuEvent| {
if event.id == open_id {
wake_main_window();
ctx_menu.send_viewport_cmd(egui::ViewportCommand::Visible(true));
ctx_menu.request_repaint();
} else if event.id == settings_id {
let _ = std::process::Command::new("cmd")
.creation_flags(CREATE_NO_WINDOW)
.args(["/C", "start", "", "ms-settings:"])
.spawn();
} else if event.id == exit_id {
std::process::exit(0);
}
}));
Some(TrayState { _tray: tray })
}
fn load_app_icon() -> Option<egui::IconData> {
let bytes = include_bytes!("../icon.png");
let img = image::load_from_memory(bytes).ok()?.into_rgba8();
let (width, height) = img.dimensions();
Some(egui::IconData { rgba: img.into_raw(), width, height })
}
#[link(name = "psapi")]
extern "system" {
fn EmptyWorkingSet(hProcess: isize) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
fn GetCurrentProcess() -> isize;
}
fn trim_own_memory() {
unsafe {
EmptyWorkingSet(GetCurrentProcess());
}
}
fn main() -> eframe::Result<()> {
let options = eframe::NativeOptions {
viewport: egui::ViewportBuilder::default()
.with_inner_size([1220.0, 800.0])
.with_min_inner_size([1020.0, 700.0])
.with_resizable(true)
            .with_decorations(false)
.with_icon(load_app_icon().unwrap_or_default()),
..Default::default()
};
eframe::run_native(
"Optiswagic",
options,
Box::new(|cc| Ok(Box::new(PcOptimizerApp::new(cc)))),
)
}

