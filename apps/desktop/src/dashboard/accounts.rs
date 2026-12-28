use super::*;
use crate::account::Event as E;
use iced::widget::column;
use pulsebar_plugins_ai::accounts::supported;
pub(super) fn chip(p: Ink, title: &'static str, msg: Option<Msg>, on: bool) -> El<'static> {
    styled_chip(p, title, msg, on, false)
}
fn styled_chip(
    p: Ink,
    title: &'static str,
    msg: Option<Msg>,
    on: bool,
    destructive: bool,
) -> El<'static> {
    button(strong(title).size(12))
        .padding([6, 9])
        .on_press_maybe(msg)
        .style(move |_, status| {
            let color = if destructive { p.warn } else { p.cyan };
            let active = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(
                    alpha(
                        if on { color } else { p.sub },
                        if active {
                            0.17
                        } else if on {
                            0.14
                        } else {
                            0.09
                        },
                    )
                    .into(),
                ),
                text_color: if status == button::Status::Disabled {
                    p.sub
                } else if on {
                    color
                } else {
                    p.fg
                },
                border: border::rounded(8),
                ..Default::default()
            }
        })
        .into()
}
pub(super) fn save(p: Ink, d: &account::Draft, blocked: bool) -> El<'static> {
    styled_chip(
        p,
        if d.busy {
            tr("Saving…")
        } else if d.confirm {
            tr("Remove")
        } else {
            tr("Save")
        },
        (!blocked && !d.busy).then_some(Msg::Account(E::Save)),
        true,
        d.confirm && !d.busy,
    )
}
pub(super) fn editor<'a>(a: &App, p: Ink, d: &'a account::Draft) -> El<'a> {
    use widget::text_input;
    let mut col = Column::new().spacing(9);
    if d.conflict(&a.config) {
        col = col.push(
            text(tr(
                "Changed on disk. Cancel and reopen to use the latest account.",
            ))
            .size(13)
            .color(p.warn),
        );
    } else if let Some(err) = d.error {
        col = col.push(text(tr(err)).size(13).color(p.warn))
    }
    if d.confirm {
        return col.push(wrap(p,column![
 strong(tr("Remove this account?")).size(15).color(p.fg),
 text(d.before.as_ref().map(|s|s.name.clone()).unwrap_or_default()).wrapping(iced::widget::text::Wrapping::Glyph).color(p.violet).size(14),
 text(tr("Monitoring and menu pins will stop. Shared credentials stay in your system store.")).size(13).color(p.sub),
 chip(p,tr("Keep account"),Some(Msg::Account(E::Confirm(false))),false),
].spacing(10))).into();
    }
    let mut types = iced::widget::Row::new().spacing(6);
    for kind in ["new-api", "sub2api", "one-api"] {
        types = types.push(chip(
            p,
            kind,
            Some(Msg::Account(E::Provider(kind))),
            d.provider == kind,
        ))
    }
    let plan = plan_url(&d.provider);
    col = col.push(
        types.push(chip(
            p,
            tr("Plans"),
            plan.is_none()
                .then_some(Msg::Account(E::Provider("glm-cn"))),
            plan.is_some(),
        )),
    );
    if plan.is_some() {
        col = col.push(section(p, tr("Coding plans · China")));
        let family = d.provider.split('-').next().unwrap_or_default();
        for group in [
            [
                ("glm-cn", "GLM"),
                ("kimi-code", "Kimi Code"),
                ("minimax-cn", "MiniMax"),
            ],
            [
                ("bl-coding", "Bailian"),
                ("ark-coding", "Volc Ark"),
                ("tencent-coding", "Tencent Cloud"),
            ],
        ] {
            let mut providers = iced::widget::Row::new().spacing(4);
            for (kind, title) in group {
                let active = kind.split('-').next() == Some(family);
                providers = providers.push(chip(
                    p,
                    tr(title),
                    Some(Msg::Account(E::Provider(if active {
                        PLANS
                            .iter()
                            .find(|x| x.0 == d.provider)
                            .map_or(kind, |x| x.0)
                    } else {
                        kind
                    }))),
                    active,
                ));
            }
            col = col.push(providers);
        }
        let mut variants = iced::widget::Row::new().spacing(4);
        for &(kind, _, _) in PLANS
            .iter()
            .filter(|(kind, _, _)| kind.split('-').next() == Some(family))
        {
            let title = match kind {
                "glm-cn" => "Coding Plan",
                "kimi-legacy" => "Legacy · weekly",
                "kimi-code" => "Current · shared",
                "minimax-cn" => "M / Token",
                "minimax-token" => "Old Token",
                "minimax-coding" => "Old Coding",
                "bl-team" => "Team",
                "bl-token" => "Token Plan",
                "ark-agent" => "Agent Plan",
                _ => "Coding Plan",
            };
            variants = variants.push(chip(
                p,
                tr(title),
                Some(Msg::Account(E::Provider(kind))),
                kind == d.provider,
            ));
        }
        col = col.push(variants);
    }
    let cli = plan_cli(&d.provider);
    let tc = d.provider == "tencent-coding";
    if let Some(url) = plan {
        let hint = if tc {
            tr("Experimental · Python 3 + tccli + Tencent SDK. Named STS profile with DescribePkg only.")
                .to_owned()
        } else if cli {
            let name = if d.provider.starts_with("ark-") {
                "arkcli"
            } else {
                "bl"
            };
            if d.fields[2].trim().is_empty() {
                msg(
                    "{} · Shared active login. A nickname does not switch accounts.",
                    &[name],
                )
            } else {
                msg("{} · Only the selected profile is used.", &[name])
            }
        } else {
            format!(
                "{} · {}",
                tr("Subscription key"),
                url.split('/').nth(2).unwrap_or_default()
            )
        };
        col = col.push(text(hint).color(p.sub).size(12));
    }
    if d.before.as_ref().is_some_and(|s| s.kind != d.provider) {
        col=col.push(text(tr("Saving resets custom paths, user ID, credentials and the old alert. Enter new values below.")).size(12).color(p.warn));
    }
    let same = d
        .before
        .as_ref()
        .filter(|s| s.url == d.fields[1] && s.kind == d.provider);
    let hint = |index: usize, configured: bool, optional| {
        if !configured {
            return optional;
        }
        match d.checks.map(|r| r[index]) {
            None => tr("Checking local store…"),
            Some(Ok(true)) => tr("Verified · blank keeps it"),
            Some(Ok(false)) => optional,
            Some(Err(issue)) => tr(issue.hint()),
        }
    };
    for (i, (label, hint)) in [
        (tr("Account name"), tr("Personal")),
        (tr("Service base URL"), "https://api.example.org"),
        if cli {
            (
                tr("CLI profile"),
                if tc {
                    tr("Required · temporary credentials")
                } else {
                    tr("Blank uses active profile")
                },
            )
        } else {
            (tr("User ID"), tr("Optional numeric ID"))
        },
        (
            if plan.is_some() {
                tr("Subscription key")
            } else {
                tr("Access token")
            },
            hint(
                0,
                same.is_some_and(|s| s.key_ref.is_some()),
                if plan.is_some() {
                    tr("Subscription key")
                } else {
                    tr("Bearer token, if needed")
                },
            ),
        ),
        (
            "Cookie",
            hint(
                1,
                same.is_some_and(|s| s.cookie_ref.is_some()),
                tr("Session cookie, if needed"),
            ),
        ),
        (
            if plan.is_some() {
                tr("Alert when remaining ≤ (%)")
            } else if d.provider == "sub2api" {
                tr("Low balance  ·  provider units")
            } else {
                tr("Low balance  ·  quota")
            },
            tr("Off until a limit is entered"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if plan.is_some() && (matches!(i, 1 | 4) || cli && i == 3 || !cli && i == 2) {
            continue;
        }
        let field = text_input(hint, &d.fields[i])
            .id(format!("field-{i}"))
            .secure(i == 3 || i == 4)
            .size(14)
            .padding([7, 10])
            .on_input(move |v| Msg::Account(E::Input(i, v)))
            .on_submit(Msg::Account(if i == 5 { E::Save } else { E::Next(false) }))
            .style(move |_, status| text_input::Style {
                background: alpha(p.pane, 0.92).into(),
                border: border::rounded(9).width(1).color(
                    if matches!(status, text_input::Status::Focused) {
                        p.cyan
                    } else if p.light {
                        rgb(0x788699)
                    } else {
                        rgb(0x78879d)
                    },
                ),
                icon: p.sub,
                placeholder: p.sub,
                value: p.fg,
                selection: alpha(p.cyan, 0.35),
            });

        col = col.push(column![section(p, label), field].spacing(3))
    }
    if plan.is_some() {
        col = col.push(chip(
            p,
            if d.pending.is_some() {
                tr("Checking…")
            } else {
                tr("Preview limits")
            },
            d.pending.is_none().then_some(Msg::Account(E::Preview)),
            false,
        ));
        if let Some(v) = &d.preview {
            col = col.push(text(v.clone()).size(12).color(p.cyan));
        }
    } else {
        col = col.push(
        text(tr(
            "Credentials stay in the system store. Changing provider or URL clears both inputs.",
        ))
        .size(12)
        .color(p.sub),
    );
    }
    if d.before.is_some() {
        col = col.push(chip(
            p,
            tr("Remove account…"),
            Some(Msg::Account(E::Confirm(true))),
            false,
        ))
    }
    col.into()
}
pub(super) fn list(a: &App, p: Ink) -> El<'static> {
    let draft = a
        .editor
        .as_ref()
        .map(|d| d.before.as_ref().map(|s| s.name.clone()));
    let mut col = column![
        row![
            p.icon(Icon::Wallet, p.violet, 17.),
            strong(tr("AI accounts")).size(14).color(p.fg).width(Fill),
            chip(
                p,
                if draft.is_some() {
                    tr("Resume")
                } else {
                    tr("+ Add")
                },
                Some(Msg::Account(E::Edit(draft.clone().flatten()))),
                true
            )
        ]
        .align_y(Alignment::Center)
        .spacing(7)
    ]
    .spacing(9);
    let mut empty = true;
    for s in a.config.sources.iter().filter(|s| supported(s)) {
        empty = false;
        let id = s.account_id();
        let enabled = !a.config.disabled.contains(&id);
        let mut group = column![
            row![
                strong(detail_title(&a.config, &s.name, a.panel_limit.width))
                    .size(14)
                    .width(Fill)
                    .color(p.fg),
                chip(
                    p,
                    tr("Edit"),
                    draft
                        .as_ref()
                        .is_none_or(|d| d.as_ref() == Some(&s.name))
                        .then(|| Msg::Account(E::Edit(Some(s.name.clone())))),
                    false
                ),
                switch(p, enabled, Msg::Toggle(id.clone()))
            ]
            .spacing(9)
            .align_y(Alignment::Center)
        ]
        .spacing(6);
        if id.starts_with("plan/") {
            let status = if enabled {
                a.data
                    .get(&id)
                    .and_then(pulsebar_plugins_ai::subscriptions::reading)
                    .map_or_else(
                        || tr("Checking…").into(),
                        |r| {
                            r.error.as_deref().map_or_else(
                                || {
                                    r.windows()
                                        .map(|(k, w)| {
                                            format!(
                                                "{} {}",
                                                tr(k),
                                                subscriptions::pct(w.remaining_percent)
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                        .join(" · ")
                                },
                                |e| tr(subscriptions::issue(e)).to_owned(),
                            )
                        },
                    )
            } else {
                tr("  ·  Paused").into()
            };
            group = group.push(
                text(format!(
                    "{}   {status}",
                    if plan_cli(&s.kind) {
                        format!(
                            "{} · {}",
                            s.kind,
                            s.plan_profile.as_deref().unwrap_or(tr("Active profile"))
                        )
                    } else {
                        s.kind.clone()
                    }
                ))
                .size(12)
                .color(p.sub),
            );
            if enabled {
                group = group.push(chip(p, tr("Details"), Some(Msg::Detail(Some(id))), false));
            }
            col = col.push(group);
            continue;
        }
        let mut status = s.kind.clone();
        let mut details = Column::new().spacing(4);
        if !enabled {
            status.push_str(tr("  ·  Paused"))
        } else if let Some(snapshot) = a.data.get(&id) {
            for c in &snapshot.cards {
                if let Card::MetricValue {
                    label, value, unit, ..
                } = c
                    && label != "Reset"
                {
                    if label == "Balance" {
                        status.push_str(&msg("  ·  Balance  {} {}", &[value, tr(unit)]))
                    } else {
                        details = details.push(
                            text(if label == "Unknown" {
                                tr(value).to_owned()
                            } else {
                                format!("{}   {} {}", tr(label), tr(value), tr(unit))
                            })
                            .size(12)
                            .color(if label == "Unknown" || label == "Retry at" {
                                p.warn
                            } else {
                                p.sub
                            })
                            .wrapping(iced::widget::text::Wrapping::Glyph),
                        );
                    }
                }
            }
        } else {
            status.push_str(tr("  ·  Connecting…"))
        }
        group = group.push(
            text(status)
                .size(13)
                .color(p.sub)
                .wrapping(iced::widget::text::Wrapping::Glyph),
        );
        group = group.push(details);
        let mut pins = iced::widget::Row::new()
            .spacing(6)
            .align_y(Alignment::Center);
        for (label, k) in [
            (tr("Balance"), id.clone()),
            (tr("Today"), format!("@today:{id}")),
        ] {
            let selected = a.config.tray.contains(&k);
            pins = pins.push(chip(
                p,
                label,
                (selected || enabled).then_some(Msg::Tray(k)),
                selected,
            ))
        }
        group = group.push(
            row![
                p.icon(Icon::Pin, p.sub, 15.),
                pins,
                Space::with_width(Fill),
                chip(
                    p,
                    tr("Retry"),
                    enabled.then_some(Msg::Action(id, String::new())),
                    false
                )
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        );
        col = col.push(Space::with_height(1)).push(group);
    }
    col = col.push(
        text(if empty {
            tr("Add a coding plan or balance account.")
        } else {
            tr("Pin metrics from details or menu settings.")
        })
        .size(12)
        .color(p.sub),
    );
    wrap(p, col)
}
