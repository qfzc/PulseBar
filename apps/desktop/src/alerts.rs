use super::*;
#[derive(Default)]
pub(super) struct Alerts(BTreeMap<(String, String), f64>);
impl Alerts {
    // An episode belongs to a reading, not to a polling job. Pausing a job
    // or editing an already-crossed limit does not imply recovery.
    pub fn retain(&mut self, old: &Config, c: &Config) {
        self.0.retain(|(id, label), last| {
            let Some(v) = limit(c, id, label) else {
                return false;
            };
            if let Some(name) = id
                .strip_prefix("ai-proxy/")
                .or_else(|| id.strip_prefix("plan/"))
            {
                let identity = |cfg: &Config| {
                    cfg.sources
                        .iter()
                        .find(|s| s.name == name)
                        .cloned()
                        .map(|mut src| {
                            src.balance_alert = None;
                            src.seconds = None;
                            src
                        })
                };
                identity(old) == identity(c) && *last <= v
            } else {
                *last >= v
            }
        })
    }
    pub fn observe(&mut self, c: &Config, s: &Snapshot) -> Vec<String> {
        let mut notices = vec![];
        for card in &s.cards {
            let (label, value, low) = match card {
                Card::ProgressBar {
                    label,
                    used,
                    total,
                    reset_hint,
                    unit,
                } if s.id.starts_with("plan/")
                    && *total > 0.
                    && (0.0..=*total).contains(used)
                    && reset_hint.as_ref().is_none_or(|t| {
                        t.parse::<u64>().is_ok_and(|n| {
                            n > std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs()
                        })
                    }) =>
                {
                    (
                        label,
                        if unit == "remaining_count" {
                            100. * used / total
                        } else {
                            100. - used
                        },
                        true,
                    )
                }
                Card::ProgressBar {
                    label, used, total, ..
                } if *total > 0.
                    && total.is_finite()
                    && *used >= 0.
                    && used <= total
                    && (s.id == "sys-core" && label == "Memory"
                        || s.id == "gpu-local"
                            && label.starts_with("GPU ")
                            && label.ends_with(" VRAM")) =>
                {
                    (label, used / total * 100., false)
                }
                Card::Sparkline { label, points, .. } if s.id == "sys-core" && label == "CPU" => {
                    let Some(v) = points.last() else { continue };
                    if !(0.0..=100.).contains(v) {
                        continue;
                    }
                    (label, f64::from(*v), false)
                }
                Card::MetricValue {
                    label,
                    value,
                    status: Status::Normal,
                    ..
                } if s.id.starts_with("ai-proxy/") && label == "Balance" => {
                    let Ok(n) = value.parse::<f64>() else {
                        continue;
                    };
                    (label, n, true)
                }
                _ => continue,
            };
            if !value.is_finite() {
                continue;
            }
            let Some(v) = limit(c, &s.id, label) else {
                continue;
            };
            let k = (s.id.clone(), label.clone());
            if if low { value <= v } else { value >= v } {
                if self.0.insert(k, value).is_none() {
                    notices.push(if s.id.starts_with("plan/") {
                        msg(
                            "{} · {} · {}% left",
                            &[&s.name, tr(label), &format!("{value:.1}")],
                        )
                    } else if low {
                        pulsebar_core::i18n::msg("{} · Low balance", &[&s.name])
                    } else {
                        pulsebar_core::i18n::msg(
                            "{} reached {}%",
                            &[pulsebar_core::i18n::tr(label), &v.to_string()],
                        )
                    })
                }
            } else {
                self.0.remove(&k);
            }
        }
        notices
    }
}
fn limit(c: &Config, id: &str, label: &str) -> Option<f64> {
    match id {
        "sys-core" if label == "CPU" => c.cpu_alert,
        "sys-core" => c.memory_alert,
        "gpu-local" => c.vram_alert,
        _ => {
            c.sources
                .iter()
                .find(|s| s.account_id() == id)?
                .balance_alert
        }
    }
}
#[test]
fn alerts_require_valid_readings_and_rearm() {
    let mut a = Alerts::default();
    let c = Config {
        vram_alert: Some(90.),
        sources: vec![Source {
            name: "A".into(),
            balance_alert: Some(10.),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut s = Snapshot {
        id: "ai-proxy/A".into(),
        name: "A".into(),
        summary: String::new(),
        cards: vec![],
    };
    for (v, n) in [
        ("10", 1),
        ("NaN", 0),
        ("Unknown", 0),
        ("9", 0),
        ("11", 0),
        ("8", 1),
    ] {
        s.cards = vec![metric("Balance", v, "quota")];
        assert_eq!(a.observe(&c, &s).len(), n)
    }
    s.id = "gpu-local".into();
    for (label, n) in [
        ("Unified memory", 0),
        ("GPU 0 VRAM", 1),
        ("GPU 0 VRAM", 0),
        ("GPU 1 VRAM", 1),
    ] {
        s.cards = vec![Card::ProgressBar {
            label: label.into(),
            used: 9.,
            total: 10.,
            unit: "GiB".into(),
            reset_hint: None,
        }];
        assert_eq!(a.observe(&c, &s).len(), n)
    }
}

#[test]
fn system_alerts_are_independent() {
    let mut a = Alerts::default();
    let c = Config {
        cpu_alert: Some(80.),
        memory_alert: Some(90.),
        ..Default::default()
    };
    let mut s = Snapshot {
        id: "sys-core".into(),
        name: "System".into(),
        summary: String::new(),
        cards: vec![],
    };
    for (cpu, mem, expected) in [
        (90., 92., 2),
        (90., 98., 0),
        (f32::NAN, 0., 0),
        (89., 95., 1),
        (50., 95., 0),
        (81., 96., 1),
    ] {
        s.cards = vec![
            Card::Sparkline {
                label: "CPU".into(),
                points: vec![cpu],
                current_text: String::new(),
            },
            Card::ProgressBar {
                label: "Memory".into(),
                used: mem,
                total: 100.,
                unit: "GiB".into(),
                reset_hint: None,
            },
        ];
        assert_eq!(a.observe(&c, &s).len(), expected)
    }
}

#[test]
fn low_balance_across_reload_and_pause() {
    let mut alerts = Alerts::default();
    let mut c = Config {
        sources: vec![Source {
            name: "Demo".into(),
            balance_alert: Some(50.),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sample = |v: f64| Snapshot {
        id: "ai-proxy/Demo".into(),
        name: "Demo".into(),
        summary: String::new(),
        cards: vec![metric("Balance", v, "quota")],
    };
    assert_eq!(alerts.observe(&c, &sample(42.)).len(), 1);
    for (paused, n) in [(false, 48.), (true, 47.), (false, 47.)] {
        let old = c.clone();
        c.sources[0].balance_alert = Some(n);
        c.disabled = if paused {
            vec!["ai-proxy/Demo".into()]
        } else {
            vec![]
        };
        alerts.retain(&old, &c);
        if !paused {
            assert!(alerts.observe(&c, &sample(42.)).is_empty())
        }
    }
    assert!(alerts.observe(&c, &sample(60.)).is_empty());
    assert_eq!(alerts.observe(&c, &sample(42.)).len(), 1);
    let old = c.clone();
    c.sources[0].url = "https://example.org".into();
    alerts.retain(&old, &c);
    assert_eq!(alerts.observe(&c, &sample(42.)).len(), 1);
}
#[test]
fn plan_episodes_are_per_window_and_rearm_only_on_recovery() {
    let mut alerts = Alerts::default();
    let cfg = Config {
        sources: vec![Source {
            name: "demo".into(),
            kind: "glm-cn".into(),
            balance_alert: Some(10.),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sample = |p| Snapshot {
        id: "plan/demo".into(),
        name: "demo".into(),
        summary: String::new(),
        cards: ["5h", "7d"]
            .iter()
            .map(|s| Card::ProgressBar {
                label: s.to_string(),
                used: p,
                total: 100.,
                unit: "%".into(),
                reset_hint: None,
            })
            .collect(),
    };
    assert_eq!(alerts.observe(&cfg, &sample(90.)).len(), 2);
    alerts.retain(&cfg, &cfg);
    assert!(alerts.observe(&cfg, &sample(100.)).is_empty());
    assert!(alerts.observe(&cfg, &sample(89.)).is_empty());
    assert_eq!(alerts.observe(&cfg, &sample(100.)).len(), 2);
}
