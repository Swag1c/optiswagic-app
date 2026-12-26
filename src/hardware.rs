use std::os::windows::process::CommandExt;
use std::process::Command;
use sysinfo::Disks;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone)]
pub struct PnpDeviceItem {
    pub name: String,
    pub class: String,
    pub status: String,
    pub instance_id: String,
}

#[derive(Clone)]
pub struct DriverItem {
    pub name: String,
    pub version: String,
    pub provider: String,
    pub status: String,
    pub instance_id: String,
}

#[derive(Clone)]
pub struct TempBlocks {
    pub cpu_board: String,
    pub gpu: String,
    pub disks: String,
}

pub fn get_disks_info() -> Vec<(String, f64, f64, String)> {
    let disks = Disks::new_with_refreshed_list();
    let mut disks_info = Vec::new();
    for disk in &disks {
        let name = disk.mount_point().to_string_lossy().to_string();
        let total = disk.total_space() as f64 / 1_073_741_824.0;
        let avail = disk.available_space() as f64 / 1_073_741_824.0;
        let kind = format!("{:?}", disk.kind());
        disks_info.push((name, total, avail, kind));
    }
    disks_info
}

pub fn detect_ram_speed(logs: &mut Vec<String>) -> String {
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$mems = Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue
if ($mems) {
    $speeds = $mems | ForEach-Object { if ($_.ConfiguredClockSpeed) { $_.ConfiguredClockSpeed } else { $_.Speed } } | Select-Object -Unique
    $spdStr = ($speeds -join '/') + ' МГц'
    $count = ($mems | Measure-Object).Count

    $names = $mems | ForEach-Object {
        $mfg = ($_.Manufacturer -replace 'Unknown|0000|04CD|029E|0198', '').Trim()
        $part = ($_.PartNumber).Trim()
        if ($part -and $part -ne 'Unknown' -and $part -ne 'Not Specified') {
            if ($mfg -and -not $part.StartsWith($mfg, [System.StringComparison]::OrdinalIgnoreCase)) {
                "$mfg $part"
            } else {
                $part
            }
        } elseif ($mfg) {
            $mfg
        } else {
            $null
        }
    } | Where-Object { $_ } | Select-Object -Unique

    $memType = switch (($mems | Select-Object -First 1).SMBIOSMemoryType) {
        26 { 'DDR4' }
        34 { 'DDR5' }
        24 { 'DDR3' }
        default { '' }
    }

    $modelStr = if ($names) { ($names -join ', ') } else { 'Модель не указана' }
    $typePrefix = if ($memType) { "$memType, " } else { '' }
    Write-Output "$modelStr ($typePrefix$spdStr, планок: $count)"
}
"#;
    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-Command", script])
        .output();

    let mut res = "Не удалось определить".to_string();
    if let Ok(out) = output {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                res = s;
            }
        }
    }
    logs.push(format!("[RAM] Память: {}", res));
    res
}
pub fn detect_temp_blocks(logs: &mut Vec<String>) -> TempBlocks {
    let script = r#"
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8;
        $cpuT = "";
        $lhm = Get-CimInstance -Namespace root/LibreHardwareMonitor -ClassName Sensor -ErrorAction SilentlyContinue | Where-Object { $PSItem.SensorType -eq 'Temperature' -and $PSItem.Name -match 'CPU|Core|Package|Tctl' } | Select-Object -First 1;
        if (-not $lhm) {
            $lhm = Get-CimInstance -Namespace root/OpenHardwareMonitor -ClassName Sensor -ErrorAction SilentlyContinue | Where-Object { $PSItem.SensorType -eq 'Temperature' -and $PSItem.Name -match 'CPU|Core|Package|Tctl' } | Select-Object -First 1;
        }
        if ($lhm -and $lhm.Value -gt 0) {
            $cpuT = "$([math]::Round($lhm.Value, 1)) °C ($($lhm.Name))";
        }
        if (-not $cpuT) {
            $tz = Get-CimInstance -ClassName Win32_PerfFormattedData_Counters_ThermalZoneInformation -ErrorAction SilentlyContinue | Where-Object { $PSItem.Temperature -gt 273 -and $PSItem.Temperature -lt 400 };
            if ($tz) {
                $vals = @();
                foreach ($z in $tz) { $vals += "$([math]::Round($z.Temperature - 273.15, 1)) °C" }
                if ($vals.Count -gt 0) { $cpuT = $vals -join ', ' }
            }
        }
        if (-not $cpuT) {
            $acpi = Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue;
            if ($acpi) {
                $vals = @();
                foreach ($t in $acpi) {
                    $c = [math]::Round(($t.CurrentTemperature - 2732) / 10.0, 1);
                    if ($c -gt 0 -and $c -lt 130) { $vals += "$c °C" }
                }
                if ($vals.Count -gt 0) { $cpuT = $vals -join ', ' }
            }
        }
        if (-not $cpuT) { $cpuT = "Закрыто платой (запустите LibreHardwareMonitor)" }

        $gpuT = "Датчик не найден";
        if (Get-Command nvidia-smi -ErrorAction SilentlyContinue) {
            $nv = nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader,nounits 2>$null;
            if ($nv) { $gpuT = "$($nv.Trim()) °C (NVIDIA)" }
        }

        $diskT = "Датчик SMART недоступен";
        $st = Get-PhysicalDisk -ErrorAction SilentlyContinue | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue | Where-Object {$PSItem.Temperature -gt 0};
        if ($st) {
            $dvals = @();
            foreach ($d in $st) { $dvals += "$($d.Temperature) °C" }
            if ($dvals.Count -gt 0) { $diskT = $dvals -join ', ' }
        }

        Write-Output "$cpuT|||$gpuT|||$diskT"
    "#;

    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-Command", script])
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let parts: Vec<&str> = stdout.split("|||").collect();
            let blocks = TempBlocks {
                cpu_board: parts.first().unwrap_or(&"Нет данных").to_string(),
                gpu: parts.get(1).unwrap_or(&"Нет данных").to_string(),
                disks: parts.get(2).unwrap_or(&"Нет данных").to_string(),
            };
            logs.push("[Датчики] Температуры компонентов обновлены.".to_string());
            return blocks;
        }
    }

    TempBlocks {
        cpu_board: "Ошибка чтения".to_string(),
        gpu: "Ошибка чтения".to_string(),
        disks: "Ошибка чтения".to_string(),
    }
}

pub fn detect_wireless_modules(logs: &mut Vec<String>) -> (String, String) {
    let script = r#"
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8;
        $wifi = Get-PnpDevice -Class Net -ErrorAction SilentlyContinue | Where-Object { $PSItem.FriendlyName -match 'Wi-Fi|Wireless|802\.11|WLAN' -and $PSItem.FriendlyName -notmatch 'Virtual|Miniport' } | Select-Object -First 1 -ExpandProperty FriendlyName;
        $bt = Get-PnpDevice -Class Bluetooth -ErrorAction SilentlyContinue | Where-Object { $PSItem.Status -eq 'OK' -and $PSItem.FriendlyName -notmatch 'Перечислитель|Enumerator|Protocol|RFCOMM' } | Select-Object -First 1 -ExpandProperty FriendlyName;
        if (-not $wifi) { $wifi = "Не обнаружен (только проводной LAN)" } else { $wifi = "Есть ($wifi)" };
        if (-not $bt) { $bt = "Не обнаружен" } else { $bt = "Есть ($bt)" };
        Write-Output "$wifi|||$bt"
    "#;

    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-Command", script])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let parts: Vec<&str> = stdout.split("|||").collect();
            let wifi = parts.first().unwrap_or(&"Неизвестно").to_string();
            let bt = parts.get(1).unwrap_or(&"Неизвестно").to_string();
            logs.push(format!("[Модули] Wi-Fi: {} | Bluetooth: {}", wifi, bt));
            (wifi, bt)
        }
        _ => ("Ошибка проверки".to_string(), "Ошибка проверки".to_string()),
    }
}

pub fn fetch_pnp_devices(logs: &mut Vec<String>) -> Vec<PnpDeviceItem> {
    let script = r#"
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8;
        Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {
            ($PSItem.Class -eq 'Net' -or $PSItem.Class -eq 'System' -or $PSItem.Class -eq 'Display') -and
            $PSItem.FriendlyName -ne $null -and $PSItem.FriendlyName -notmatch 'WAN Miniport|Корневой|Перечислитель'
        } | Select-Object -First 70 | ForEach-Object {
            "$($PSItem.Class)|||$($PSItem.Status)|||$($PSItem.FriendlyName)|||$($PSItem.InstanceId)"
        }
    "#;

    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-Command", script])
        .output();

    let mut devices = Vec::new();
    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split("|||").collect();
                if parts.len() == 4 {
                    devices.push(PnpDeviceItem {
                        class: parts[0].trim().to_string(),
                        status: parts[1].trim().to_string(),
                        name: parts[2].trim().to_string(),
                instance_id: parts[3].trim().to_string(),
                    });
                }
            }
        }
    }
    logs.push(format!("[Устройства] Загружено {} устройств.", devices.len()));
    devices
}

pub fn detect_gpus(logs: &mut Vec<String>) -> Vec<String> {
    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-Command",
            r#"[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name"#,
        ])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let gpus: Vec<String> = stdout
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();

            if gpus.is_empty() {
                vec!["Не определена".to_string()]
            } else {
                for g in &gpus {
                    logs.push(format!("[GPU] Обнаружена видеокарта: {}", g));
                }
                gpus
            }
        }
        _ => vec!["Ошибка определения GPU".to_string()],
}
}
pub fn detect_drivers(logs: &mut Vec<String>) -> Vec<DriverItem> {
let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8;
Get-CimInstance Win32_PnPSignedDriver | Where-Object {
$PSItem.DeviceName -ne $null -and
$PSItem.DeviceName -notmatch 'WAN Miniport|Корневой|Перечислитель' -and
($PSItem.DeviceClass -match 'DISPLAY|NET|MEDIA|USB|SYSTEM')
} | Select-Object -First 45 | ForEach-Object {
"$($PSItem.DeviceName)|||$($PSItem.DriverVersion)|||$($PSItem.DriverProviderName)|||$($PSItem.DeviceID)"
}
"#;
let output = Command::new("powershell")
.creation_flags(CREATE_NO_WINDOW)
.args(["-NoProfile", "-Command", script])
.output();
let mut list = Vec::new();
if let Ok(out) = output {
if out.status.success() {
let stdout = String::from_utf8_lossy(&out.stdout);
for line in stdout.lines() {
let parts: Vec<&str> = line.split("|||").collect();
if parts.len() == 4 {
list.push(DriverItem {
name: parts[0].trim().to_string(),
version: parts[1].trim().to_string(),
provider: parts[2].trim().to_string(),
status: "OK".to_string(),
                instance_id: parts[3].trim().to_string(),
});
}
}
}
}
logs.push(format!("[Драйверы] Найдено {} драйверов.", list.len()));
list
}
pub fn open_device_properties(
                instance_id: &str) { let full_arg = format!("devmgr.dll,DeviceProperties_RunDLL /DeviceID \"{}\"", instance_id); let _ = std::process::Command::new("rundll32.exe").raw_arg(full_arg).spawn(); }
pub fn check_internet_connection(logs: &mut Vec<String>) -> String {
    use std::net::{SocketAddr, TcpStream};
    use std::time::{Duration, Instant};

    let addr = SocketAddr::from(([8, 8, 8, 8], 53));
    let start = Instant::now();
    let res = match TcpStream::connect_timeout(&addr, Duration::from_millis(2000)) {
        Ok(_) => {
            let ms = start.elapsed().as_millis();
            format!("Онлайн — Пинг: {} мс (8.8.8.8)", ms)
        }
        Err(_) => "Нет подключения к интернету".to_string(),
    };
    logs.push(format!("[Сеть] {}", res));
    res
}
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub location: String,
    pub reg_path: String,
    pub approved_path: String,
    pub enabled: bool,
}

pub fn fetch_startup_items(logs: &mut Vec<String>) -> Vec<StartupItem> {
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$sources = @(
    @{ Label = 'Реестр (HKCU)'; Path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; App = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run' },
    @{ Label = 'Реестр (HKLM x64)'; Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run'; App = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run' },
    @{ Label = 'Реестр (HKLM x86)'; Path = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run'; App = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run' }
)
foreach ($src in $sources) {
    if (Test-Path $src.Path) {
        $props = Get-ItemProperty -Path $src.Path
        $appProps = if (Test-Path $src.App) { Get-ItemProperty -Path $src.App -ErrorAction SilentlyContinue } else { $null }
        foreach ($p in $props.PSObject.Properties) {
            if ($p.Name -in @('PSPath','PSParentPath','PSChildName','PSDrive','PSProvider')) { continue }
            $en = '1'
            if ($appProps -and $appProps.PSObject.Properties[$p.Name]) {
                $bytes = $appProps.$($p.Name)
                if ($bytes -is [byte[]] -and $bytes.Length -gt 0 -and ($bytes[0] -band 1) -eq 1) {
                    $en = '0'
                }
            }
            $val = ($p.Value -replace '[\r\n|]', ' ').Trim()
            Write-Output "$($p.Name)|$val|$($src.Label)|$($src.Path)|$($src.App)|$en"
        }
    }
}
$folders = @(
    @{ Label = 'Папка Автозагрузка (User)'; Dir = [Environment]::GetFolderPath('Startup'); App = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder' },
    @{ Label = 'Папка Автозагрузка (All)'; Dir = [Environment]::GetFolderPath('CommonStartup'); App = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder' }
)
foreach ($f in $folders) {
    if (Test-Path $f.Dir) {
        $appProps = if (Test-Path $f.App) { Get-ItemProperty -Path $f.App -ErrorAction SilentlyContinue } else { $null }
        Get-ChildItem -Path $f.Dir -File | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object {
            $en = '1'
            if ($appProps -and $appProps.PSObject.Properties[$_.Name]) {
                $bytes = $appProps.$($_.Name)
                if ($bytes -is [byte[]] -and $bytes.Length -gt 0 -and ($bytes[0] -band 1) -eq 1) {
                    $en = '0'
                }
            }
            Write-Output "$($_.Name)|$($_.FullName)|$($f.Label)|FOLDER:$($_.FullName)|$($f.App)|$en"
        }
    }
}
"#;
    let output = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-Command", script])
        .output();

    let mut list = Vec::new();
    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                let parts: Vec<&str> = line.splitn(6, '|').collect();
                if parts.len() == 6 {
                    list.push(StartupItem {
                        name: parts[0].trim().to_string(),
                        command: parts[1].trim().to_string(),
                        location: parts[2].trim().to_string(),
                        reg_path: parts[3].trim().to_string(),
                        approved_path: parts[4].trim().to_string(),
                        enabled: parts[5].trim() == "1",
                    });
                }
            }
        }
    }
    logs.push(format!("[Автозагрузка] Найдено элементов: {}", list.len()));
    list
}
