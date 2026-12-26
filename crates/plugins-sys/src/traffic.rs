// Only the byte counters are displayed. Avoid resolving every IP and MAC
// address on every sample. Keep sysinfo on other hosts and as a fallback.
#[cfg(target_os = "macos")]
use std::collections::HashMap;
#[cfg(target_os = "macos")]
type Counters = HashMap<[libc::c_char; libc::IFNAMSIZ], (u64, u64)>;

pub enum Traffic {
    Portable(sysinfo::Networks),
    #[cfg(target_os = "macos")]
    Darwin {
        buffer: Vec<libc::ifmibdata>,
        last: Counters,
    },
}
impl Traffic {
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            let mut buffer = Vec::new();
            if let Some(last) = read(&mut buffer) {
                return Self::Darwin { buffer, last };
            }
        }
        Self::Portable(sysinfo::Networks::new_with_refreshed_list())
    }
    pub fn delta(&mut self) -> Option<(u64, u64)> {
        match self {
            Self::Portable(net) => {
                net.refresh(true);
                Some(
                    net.iter()
                        .filter(|(n, _)| !n.starts_with("lo"))
                        .fold((0, 0), |a, (_, n)| {
                            (a.0 + n.received(), a.1 + n.transmitted())
                        }),
                )
            }
            #[cfg(target_os = "macos")]
            Self::Darwin { buffer, last } => {
                let Some(next) = read(buffer) else {
                    *self = Self::Portable(sysinfo::Networks::new_with_refreshed_list());
                    return None;
                };
                let result = diff(last, &next);
                *last = next;
                Some(result)
            }
        }
    }
}
#[cfg(target_os = "macos")]
fn diff(last: &Counters, next: &Counters) -> (u64, u64) {
    next.iter()
        .filter_map(|(name, (rx, tx))| {
            let (old_rx, old_tx) = last.get(name)?;
            Some((rx.saturating_sub(*old_rx), tx.saturating_sub(*old_tx)))
        })
        .fold((0, 0), |a, b| {
            (a.0.saturating_add(b.0), a.1.saturating_add(b.1))
        })
}

#[cfg(target_os = "macos")]
fn read(buffer: &mut Vec<libc::ifmibdata>) -> Option<Counters> {
    use libc::{CTL_NET, IFDATA_GENERAL, IFMIB_IFALLDATA, NETLINK_GENERIC, PF_LINK, ifmibdata};
    let mut mib = [
        CTL_NET,
        PF_LINK,
        NETLINK_GENERIC,
        IFMIB_IFALLDATA,
        0,
        IFDATA_GENERAL,
    ];
    let stride = size_of::<ifmibdata>();
    // Darwin's net.link.generic.ifalldata returns an array of ifmibdata
    // records, one per interface. Retry once if the list grew.
    for _ in 0..2 {
        if buffer.is_empty() {
            let mut bytes = 0;
            // SAFETY: a null output requests the length. All pointers live for this call.
            if unsafe {
                libc::sysctl(
                    mib.as_mut_ptr(),
                    6,
                    std::ptr::null_mut(),
                    &mut bytes,
                    std::ptr::null_mut(),
                    0,
                )
            } != 0
                || bytes == 0
            {
                return None;
            }
            buffer.resize_with(bytes.div_ceil(stride) + 4, || {
                // SAFETY: the Darwin C struct consists of scalar counters and fixed arrays.
                unsafe { std::mem::zeroed() }
            });
        }
        let capacity = buffer.len() * stride;
        let mut bytes = capacity;
        // SAFETY: writable, aligned storage is sized for exactly capacity bytes.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                6,
                buffer.as_mut_ptr().cast(),
                &mut bytes,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || bytes > capacity {
            buffer.clear();
            continue;
        }
        if bytes == 0 || !bytes.is_multiple_of(stride) {
            return None;
        }
        let mut counters = Counters::new();
        for record in &buffer[..bytes / stride] {
            if record.ifmd_flags & libc::IFF_LOOPBACK as u32 != 0 {
                continue;
            }
            let mut name = record.ifmd_name;
            if let Some(end) = name.iter().position(|&c| c == 0) {
                name[end..].fill(0)
            }
            let stats = record.ifmd_data;
            counters.insert(name, (stats.ifi_ibytes, stats.ifi_obytes));
        }
        return (!counters.is_empty()).then_some(counters);
    }
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn join_remove_and_reset() {
        let key = |n| [n; libc::IFNAMSIZ];
        let old = Counters::from([(key(1), (40, 80)), (key(2), (900, 900))]);
        let new = Counters::from([(key(1), (10, 123)), (key(3), (9000, 9000))]);
        assert_eq!(diff(&old, &new), (0, 43));
    }
    #[test]
    fn live_darwin_counters() {
        let mut buffer = vec![];
        let values = read(&mut buffer).expect("Darwin interface counters");
        assert!(values.keys().all(|k| k[0] != 0));
        assert!(read(&mut buffer).is_some());
    }
}
