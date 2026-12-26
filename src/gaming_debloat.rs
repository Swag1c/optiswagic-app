use crate::theme;
use eframe::egui;

#[derive(Default)]
pub struct GamingDebloatState {
    pub game_mode_active: bool,
}

pub fn render_gaming_and_debloat(
    ui: &mut egui::Ui,
    is_pro: bool,
    state: &mut GamingDebloatState,
    show_activate_window: &mut bool,
    cmd_to_run: &mut Option<(String, String)>,
    clean_ram_now: &mut bool,
) {
    let pal = theme::get_palette(if ui.visuals().dark_mode { 0 } else { 5 }, 0);
    let rounding = 8.0;

    egui::ScrollArea::vertical().show(ui, |ui| {
        // --- 1. БЫСТРЫЙ ИГРОВОЙ БУСТ ---
        theme::card(ui, &pal, rounding, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("▲ Мгновенный игровой режим (Game Boost)").strong().size(15.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.game_mode_active {
                        ui.colored_label(egui::Color32::LIGHT_GREEN, "◉ Буст активен");
                    } else {
                        ui.label(egui::RichText::new("◉ Стандартный режим").color(pal.text_secondary).small());
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Освобождает оперативную память, включает максимальную производительность GPU и отключает фоновые службы Windows.")
                    .color(pal.text_secondary),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let boost_btn = egui::Button::new(
                    egui::RichText::new("⚡ Активировать максимальный FPS")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(pal.accent)
                .rounding(egui::Rounding::same(rounding));

                if ui.add(boost_btn).clicked() {
                    if is_pro {
                        state.game_mode_active = true;
                        *clean_ram_now = true;
                        let s = r#"powercfg -duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; powercfg /setactive e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; New-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name 'HwSchMode' -Value 2 -PropertyType DWord -Force | Out-Null; New-ItemProperty -Path 'HKCU:\Software\Microsoft\GameBar' -Name 'AutoGameModeEnabled' -Value 1 -PropertyType DWord -Force | Out-Null; Stop-Service -Name 'SysMain','WSearch' -Force -ErrorAction SilentlyContinue; Write-Output 'Максимальный игровой буст включён!'"#;
                        *cmd_to_run = Some(("Игровой буст (Макс. FPS)".to_string(), s.to_string()));
                    } else {
                        *show_activate_window = true;
                    }
                }

                if ui.button("✦ Очистить ОЗУ перед запуском игры").clicked() {
                    *clean_ram_now = true;
                }

                if ui.button("🖱 Отключить акселерацию мыши (1:1 Raw)").clicked() {
                    let s = r#"Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseSpeed' -Value '0'; Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseThreshold1' -Value '0'; Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseThreshold2' -Value '0'; Write-Output 'Акселерация мыши отключена (применится после перезахода).'"#;
                    *cmd_to_run = Some(("Отключение акселерации мыши".to_string(), s.to_string()));
                }
            });
        });

        ui.add_space(10.0);

        // --- 2. ТОНКАЯ НАСТРОЙКА СИСТЕМЫ ДЛЯ ИГР ---
        ui.columns(2, |cols| {
            theme::card(&mut cols[0], &pal, rounding, |ui| {
                ui.label(egui::RichText::new("🎮 Графика и DirectX").strong().size(15.0));
                ui.add_space(6.0);
                if ui.button("⚡ Включить Hardware GPU Scheduling (HAGS)").clicked() {
                    *cmd_to_run = Some((
                        "Включение HAGS".to_string(),
                        r#"New-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name 'HwSchMode' -Value 2 -PropertyType DWord -Force | Out-Null; Write-Output 'HAGS включён (требуется перезагрузка).'"#.to_string(),
                    ));
                }
                ui.add_space(4.0);
                if ui.button("✕ Отключить Xbox Game Bar и запись экрана (DVR)").clicked() {
                    *cmd_to_run = Some((
                        "Отключение Xbox DVR".to_string(),
                        r#"New-ItemProperty -Path 'HKCU:\System\GameConfigStore' -Name 'GameDVR_Enabled' -Value 0 -PropertyType DWord -Force | Out-Null; New-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' -Name 'AppCaptureEnabled' -Value 0 -PropertyType DWord -Force | Out-Null; Write-Output 'Xbox Game DVR отключён!'"#.to_string(),
                    ));
                }
                ui.add_space(4.0);
                if ui.button("↻ Сбросить кэш шейдеров DirectX").clicked() {
                    *cmd_to_run = Some((
                        "Очистка кэша шейдеров".to_string(),
                        r#"Remove-Item -Path "$env:LOCALAPPDATA\D3DSCache\*" -Recurse -Force -ErrorAction SilentlyContinue; Write-Output 'Кэш шейдеров DirectX очищен.'"#.to_string(),
                    ));
                }
            });

            theme::card(&mut cols[1], &pal, rounding, |ui| {
                ui.label(egui::RichText::new("⚡ Задержки и приоритет CPU").strong().size(15.0));
                ui.add_space(6.0);
                if ui.button("⚡ Приоритет CPU на активное окно игры").clicked() {
                    *cmd_to_run = Some((
                        "Приоритет CPU для игр".to_string(),
                        r#"Set-ItemProperty -Path 'HKLM:\SYSTEM\CurrentControlSet\Control\PriorityControl' -Name 'Win32PrioritySeparation' -Value 38 -Type DWord -Force; Write-Output 'Win32PrioritySeparation = 0x26 (Макс. приоритет играм).'"#.to_string(),
                    ));
                }
                ui.add_space(4.0);
                if ui.button("⚡ Отключить парковку ядер процессора").clicked() {
                    *cmd_to_run = Some((
                        "Отключение парковки ядер".to_string(),
                        r#"powercfg -setacvalueindex scheme_current sub_processor CPMINCORES 100; powercfg -setactive scheme_current; Write-Output 'Все ядра CPU работают на 100% без засыпания.'"#.to_string(),
                    ));
                }
                ui.add_space(4.0);
                if ui.button("🔋 Включить схему «Максимальная производительность»").clicked() {
                    *cmd_to_run = Some((
                        "Схема максимальной производительности".to_string(),
                        r#"powercfg -duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; powercfg /setactive e9a42b02-d5df-448d-aa00-03f14749eb61 | Out-Null; Write-Output 'Схема питания активирована!'"#.to_string(),
                    ));
                }
            });
        });

        ui.add_space(10.0);

        // --- 3. УДАЛЕНИЕ ВСТРОЕННОГО МУСОРА (DEBLOAT UWP) ---
        theme::card(ui, &pal, rounding, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("✕ Удаление встроенного мусора Windows (UWP Debloat)").strong().size(15.0));
                if !is_pro {
                    ui.colored_label(egui::Color32::GOLD, "◈ Доступно в Pro");
                }
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Удаляет предустановленные приложения, которые висят в фоне и тратят ресурсы системы.")
                    .color(pal.text_secondary),
            );
            ui.add_space(8.0);

            let uwp_apps = [
                ("Cortana", "Microsoft.549981C3F5F10"),
                ("Xbox App", "Microsoft.XboxApp"),
                ("Новости и Погода", "Microsoft.BingWeather"),
                ("Карты Windows", "Microsoft.WindowsMaps"),
                ("Почта и Календарь", "microsoft.windowscommunicationsapps"),
                ("Советы Windows", "Microsoft.Getstarted"),
                ("Центр отзывов", "Microsoft.WindowsFeedbackHub"),
                ("OneDrive (Удалить)", "OneDrive"),
            ];

            ui.horizontal_wrapped(|ui| {
                for (label, pkg) in uwp_apps {
                    if ui.button(format!("✕ {}", label)).clicked() {
                        if !is_pro {
                            *show_activate_window = true;
                        } else if pkg == "OneDrive" {
                            let s = r#"Stop-Process -Name OneDrive -Force -ErrorAction SilentlyContinue; if (Test-Path "$env:SystemRoot\SysWOW64\OneDriveSetup.exe") { Start-Process "$env:SystemRoot\SysWOW64\OneDriveSetup.exe" "/uninstall" -Wait } Write-Output 'OneDrive удалён!'"#;
                            *cmd_to_run = Some(("Удаление OneDrive".to_string(), s.to_string()));
                        } else {
                            let s = format!(
                                "Get-AppxPackage *{}* | Remove-AppxPackage -ErrorAction SilentlyContinue; Write-Output 'Удалено: {}'",
                                pkg, label
                            );
                            *cmd_to_run = Some((format!("Удаление {}", label), s));
                        }
                    }
                }
            });
        });
    });
}