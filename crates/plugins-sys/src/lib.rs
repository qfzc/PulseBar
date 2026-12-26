mod traffic;
use pulsebar_core::*;
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};
use traffic::Traffic;
pub fn plugins() -> Vec<Plugin> {
    vec![
        Box::new(Sys {
            sys: System::new(),
            net: Traffic::new(),
            disk: Disks::new(),
            last: Instant::now(),
            history: vec![],
        }),
        Box::new(Gpu),
    ]
}
struct Sys {
    sys: System,
    net: Traffic,
    disk: Disks,
    last: Instant,
    history: Vec<f32>,
}
fn bar(label: &str, used: u64, total: u64) -> Card {
    Card::ProgressBar {
        label: label.into(),
        used: used as f64 / 1073741824.,
        total: total as f64 / 1073741824.,
        unit: "GiB".into(),
        reset_hint: None,
    }
}
#[async_trait]
impl MonitorPlugin for Sys {
    fn id(&self) -> &str {
        "sys-core"
    }
    fn name(&self) -> &str {
        "System"
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(2)
    }
    async fn collect(&mut self) -> Vec<Card> {
        let s = &mut self.sys;
        if self.history.is_empty() {
            s.refresh_cpu_usage();
            tokio::time::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50))
                .await
        }
        s.refresh_cpu_usage();
        s.refresh_memory();
        let transfer = self.net.delta();
        let kind = sysinfo::DiskRefreshKind::nothing().with_storage();
        if self.disk.is_empty() {
            self.disk.refresh_specifics(true, kind)
        } else {
            for d in self
                .disk
                .list_mut()
                .iter_mut()
                .filter(|d| cfg!(windows) || d.mount_point() == std::path::Path::new("/"))
            {
                d.refresh_specifics(kind);
            }
        }
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        let cpu = s.global_cpu_usage();
        self.history.push(cpu);
        if self.history.len() > 60 {
            self.history.remove(0);
        }
        let mut c = vec![
            Card::Sparkline {
                label: "CPU".into(),
                points: self.history.clone(),
                current_text: format!("{cpu:.1}%"),
            },
            bar("Memory", used_memory(s), s.total_memory()),
            bar("Swap", s.used_swap(), s.total_swap()),
            metric(
                "Down / Up",
                transfer
                    .map(|(down, up)| {
                        format!(
                            "{:.1} / {:.1}",
                            down as f64 / dt / 1024.,
                            up as f64 / dt / 1024.
                        )
                    })
                    .unwrap_or_else(|| "Unknown".into()),
                "KiB/s",
            ),
        ];
        if let Some(d) = self
            .disk
            .iter()
            .find(|d| {
                d.mount_point() == std::path::Path::new(if cfg!(windows) { r"C:\" } else { "/" })
            })
            .or_else(|| self.disk.first())
        {
            c.push(bar(
                "Disk",
                d.total_space().saturating_sub(d.available_space()),
                d.total_space(),
            ))
        }
        c.push(Card::StatusList {
            items: s
                .cpus()
                .iter()
                .enumerate()
                .map(|(i, core)| Item {
                    title: format!("Core {}", i + 1),
                    subtitle: String::new(),
                    badge: format!("{:.0}%", core.cpu_usage()),
                    action_id: None,
                })
                .collect(),
        });
        c
    }
    fn tray_summary(&self, _: &[Card]) -> String {
        format!("CPU {:.0}%", self.sys.global_cpu_usage())
    }
}
struct Gpu;
#[async_trait]
impl MonitorPlugin for Gpu {
    fn id(&self) -> &str {
        "gpu-local"
    }
    fn name(&self) -> &str {
        "Graphics"
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(3)
    }
    fn tray_summary(&self, cards: &[Card]) -> String {
        cards
            .iter()
            .filter_map(|c| match c {
                Card::MetricValue {
                    label, value, unit, ..
                } if label.starts_with("GPU") && (unit == "%" || value.ends_with('%')) => {
                    Some(format!("{label} {value}{unit}"))
                }
                _ => None,
            })
            .next()
            .unwrap_or_else(|| "GPU Unknown".into())
    }
    async fn collect(&mut self) -> Vec<Card> {
        #[cfg(target_os = "macos")]
        {
            #[cfg(target_arch = "x86_64")]
            if !translated() {
                return nvml_cards();
            }
            let mut s = System::new();
            s.refresh_memory();
            let mut c = vec![bar("Unified memory", used_memory(&s), s.total_memory())];
            let usage = apple_usage();
            c.push(metric(
                "GPU",
                usage.map(|x| format!("{x}%")).unwrap_or("Unknown".into()),
                "",
            ));
            c
        }
        #[cfg(not(target_os = "macos"))]
        {
            nvml_cards()
        }
    }
}
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn nvml_cards() -> Vec<Card> {
    use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};
    let mut c = vec![];
    if let Ok(n) = Nvml::init() {
        for i in 0..n.device_count().unwrap_or(0) {
            if let Ok(d) = n.device_by_index(i) {
                if let Ok(m) = d.memory_info() {
                    c.push(bar(&format!("GPU {i} VRAM"), m.used, m.total))
                }
                if let Ok(u) = d.utilization_rates() {
                    c.push(metric(&format!("GPU {i}"), u.gpu, "%"))
                }
                if let Ok(t) = d.temperature(TemperatureSensor::Gpu) {
                    c.push(metric(&format!("GPU {i} temperature"), t, "°C"))
                }
            }
        }
    }
    if c.is_empty() {
        unknown("No supported GPU")
    } else {
        c
    }
}

// sysinfo 0.37 computes bytes using sysconf(_SC_PAGESIZE). Rosetta reports
// guest pages there, whereas Mach VM counters are in host pages.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn sysctl(name: &std::ffi::CStr) -> Option<u64> {
    let mut data = 0u64;
    let mut len = std::mem::size_of_val(&data);
    let ok = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            std::ptr::addr_of_mut!(data).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (ok == 0 && matches!(len, 4 | 8)).then_some(data)
}
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn translated() -> bool {
    static TRANSLATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRANSLATED.get_or_init(|| sysctl(c"sysctl.proc_translated") == Some(1))
}
/// Both Apple Silicon cards read the same machine-wide RAM pool.
/// Rosetta reports x86_64, but does not change the physical memory model.
pub fn shared_gpu_memory() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        translated()
    }
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    {
        cfg!(all(target_os = "macos", target_arch = "aarch64"))
    }
}
fn used_memory(system: &System) -> u64 {
    let used = system.used_memory();
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    if translated() {
        let guest = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if let Some(host) = sysctl(c"vm.pagesize")
            && guest > 0
            && host > 0
        {
            return (used / guest as u64).saturating_mul(host);
        }
    }
    used
}

// Read only PerformanceStatistics. Avoid serializing the entire IORegistry on every tick.
#[cfg(target_os = "macos")]
fn apple_usage() -> Option<u32> {
    use std::ffi::{c_char, c_void};
    type Ref = *const c_void;
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> Ref;
        fn IOServiceGetMatchingService(port: u32, matching: Ref) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: Ref,
            allocator: Ref,
            options: u32,
        ) -> Ref;
        fn IOObjectRelease(entry: u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: Ref, s: *const c_char, encoding: u32) -> Ref;
        fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
        fn CFNumberGetValue(n: Ref, ty: isize, val: *mut i32) -> bool;
        fn CFGetTypeID(v: Ref) -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFRelease(v: Ref);
    }
    // Matching consumes its dictionary. Create returns owned values, Get borrows.
    unsafe {
        let null = std::ptr::null();
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"AGXAccelerator".as_ptr()));
        if service == 0 {
            return None;
        }
        let key = CFStringCreateWithCString(null, c"PerformanceStatistics".as_ptr(), 0x08000100);
        let dict = IORegistryEntryCreateCFProperty(service, key, null, 0);
        CFRelease(key);
        IOObjectRelease(service);
        if dict.is_null() {
            return None;
        }
        let mut result = None;
        if CFGetTypeID(dict) == CFDictionaryGetTypeID() {
            let key = CFStringCreateWithCString(null, c"Device Utilization %".as_ptr(), 0x08000100);
            let n = CFDictionaryGetValue(dict, key);
            CFRelease(key);
            let mut val = 0;
            if !n.is_null()
                && CFGetTypeID(n) == CFNumberGetTypeID()
                && CFNumberGetValue(n, 3, &mut val)
                && (0..=100).contains(&val)
            {
                result = Some(val as u32)
            }
        }
        CFRelease(dict);
        result
    }
}
