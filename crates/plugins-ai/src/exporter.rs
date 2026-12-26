use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Gpu {
    util: Option<f64>,
    temp: Option<f64>,
    used: Option<f64>,
    free: Option<f64>,
}
pub fn dcgm(body: &str) -> Vec<Card> {
    let mut devices = BTreeMap::<&str, Gpu>::new();
    for line in body.lines().filter(|s| !s.starts_with('#')) {
        let Some((name, rest)) = line.split_once('{') else {
            continue;
        };
        let Some((labels, values)) = rest.split_once('}') else {
            continue;
        };
        let Some(index) = labels
            .split(',')
            .find_map(|p| p.trim().strip_prefix("gpu=\"")?.strip_suffix('"'))
        else {
            continue;
        };
        if index.parse::<u16>().is_err() {
            continue;
        }
        let Some(value) = values
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|x| (0.0..1e9).contains(x))
        else {
            continue;
        };
        match name {
            "DCGM_FI_DEV_GPU_UTIL" if value <= 100. => {
                devices.entry(index).or_default().util = Some(value)
            }
            "DCGM_FI_DEV_GPU_TEMP" => devices.entry(index).or_default().temp = Some(value),
            "DCGM_FI_DEV_FB_USED" => devices.entry(index).or_default().used = Some(value),
            "DCGM_FI_DEV_FB_FREE" => devices.entry(index).or_default().free = Some(value),
            _ => {}
        }
    }
    let mut cards = vec![];
    for (i, d) in devices {
        if let Some(x) = d.util {
            cards.push(metric(&format!("GPU {i}"), x, "%"))
        }
        if let Some(x) = d.temp {
            cards.push(metric(&format!("GPU {i} temperature"), x, "°C"))
        }
        if let Some(used) = d.used {
            let label = format!("GPU {i} VRAM");
            if let Some(free) = d.free {
                cards.push(Card::ProgressBar {
                    label,
                    used,
                    total: used + free,
                    unit: "MiB".into(),
                    reset_hint: None,
                })
            } else {
                cards.push(metric(&label, used, "MiB"))
            }
        }
    }
    if cards.is_empty() {
        unknown("No DCGM metrics")
    } else {
        cards
    }
}
#[test]
fn parse_exporter() {
    let cards = dcgm(
        r#"# HELP
DCGM_FI_DEV_GPU_UTIL{gpu="0",device="nvidia0"} 40
DCGM_FI_DEV_FB_FREE{gpu="0"} 256
DCGM_FI_DEV_FB_USED{gpu="0"} 512
DCGM_FI_DEV_GPU_TEMP{gpu="1"} 9223372036854775794
"#,
    );
    assert_eq!(cards.len(), 2);
    assert!(matches!(&cards[1],Card::ProgressBar{total,..} if *total==768.))
}
