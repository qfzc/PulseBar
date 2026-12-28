use super::*;
use serde_json::json;
const AT: i64 = 1_700_000_000;
fn round_trip(kind: &str, value: Value) -> Reading {
    let r = decode(kind, &value, AT).unwrap();
    let snapshot = Snapshot {
        id: "plan/example".into(),
        name: "example".into(),
        summary: String::new(),
        cards: r.cards(),
    };
    assert_eq!(reading(&snapshot), Some(r.clone()));
    r
}
#[test]
fn glm_shuffled_windows_and_utc() {
    let r = round_trip(
        "glm-cn",
        json!({"data":{"limits":[
        {"type":"TIME_LIMIT","percentage":0,"unit":5,"number":1},
        {"type":"CREDIT_LIMIT","percentage":100,"unit":6,"number":1,"nextResetTime":1800000000000i64},
        {"type":"OTHER","percentage":60},
        {"type":"TOKENS_LIMIT","percentage":25,"unit":3,"number":5,"nextResetTime":"2027-01-15T16:00:00+08:00"}
        ]}}),
    );
    assert_eq!(r.additional["MCP"].remaining_percent, 100.);
    assert_eq!(r.seven_day.as_ref().unwrap().remaining_percent, 0.);
    assert_eq!(r.seven_day.unwrap().resets_at, Some(1800000000));
    assert_eq!(r.five_hour.unwrap().resets_at, Some(1800000000));
    assert_eq!(
        decode(
            "glm-cn",
            &json!({"data":{"limits":[{"type":"TOKENS_LIMIT","percentage":2}]}}),
            AT
        ),
        Err(EMPTY)
    );
}
#[test]
fn mini_directions_and_only_week() {
    let r = round_trip(
        "minimax-cn",
        json!({"model_remains":[{"model_name":"video","current_interval_used_percent":"99%"},{"model_name":"general","current_interval_status":3,"current_interval_used_percent":"0%","current_weekly_used_percent":"19%","weekly_end_time":1800000000}]}),
    );
    assert!(r.five_hour.is_none());
    assert_eq!(r.seven_day.unwrap().remaining_percent, 81.);
    let r = round_trip(
        "minimax-token",
        json!({"data":{"model_remains":[{"model_name":"general","current_interval_remaining_percent":"19"}]}}),
    );
    assert_eq!(r.five_hour.unwrap().remaining_percent, 19.);
    let r = round_trip(
        "minimax-coding",
        json!({"model_remains":[{"model_name":"M2","current_interval_usage_count":25,"current_interval_total_count":100},{"model_name":"M3","current_weekly_usage_count":0,"current_weekly_total_count":100}]}),
    );
    assert_eq!(r.additional["M2 · 5h"].remaining_percent, 25.);
    assert_eq!(r.additional["M3 · 7d"].remaining_percent, 0.);
    assert_eq!(
        decode("minimax-cn", &json!({"base_resp":{"status_code":1016}}), AT),
        Err(AUTH)
    );
}
#[test]
fn kimi_no_assumed_week() {
    let r = round_trip(
        "kimi-code",
        json!({"usage":{"used":"30","limit":"100"},"limits":[
 {"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"remaining":"75","limit":"100"}},
 {"window":{"duration":1,"timeUnit":"MONTH"},"detail":{"used":0,"limit":100}},
 {"name":"Extra Usage","used":10,"limit":20}]}),
    );
    assert!(r.seven_day.is_none());
    assert_eq!(r.additional["Extra"].remaining_percent, 50.);
    assert_eq!(r.additional["Summary"].remaining_percent, 70.);
    assert_eq!(r.additional["1mo"].used_percent, 0.);
    assert_eq!(r.five_hour.unwrap().used_percent, 25.);
    assert_eq!(
        round_trip(
            "kimi-code",
            json!({"usage":{"name":"Weekly","used":"1","limit":"2"}})
        )
        .seven_day
        .unwrap()
        .used_percent,
        50.
    );
}
#[test]
fn bailian_fraction_missing_and_expired() {
    let r = round_trip(
        "bl-coding",
        json!({"perWeek":{},"perBillMonth":{"percentage":0.37},"per5Hour":{"usedQuota":1,"totalQuota":2}}),
    );
    assert_eq!(r.additional["1mo"].used_percent, 37.);
    assert!(r.seven_day.is_none());
    let r = round_trip(
        "bl-token",
        json!({"hasQuotaData":true,"per1DayPercentage":0,"per1WeekPercentage":1}),
    );
    assert_eq!(r.additional["1d"].used_percent, 0.);
    assert_eq!(r.seven_day.unwrap().remaining_percent, 0.);
    for (v, e) in [
        (json!({"hasQuotaData":false,"per5HourPercentage":0}), EMPTY),
        (json!({"hasQuotaData":true,"per5HourPercentage":25}), BAD),
        (
            json!({"hasQuotaData":true,"per5HourPercentage":0.2,"per5HourResetTime":AT}),
            "expired",
        ),
        (
            json!({"hasQuotaData":true,"per5HourPercentage":0.2,"per5HourResetTime":"invalid"}),
            BAD,
        ),
    ] {
        assert_eq!(decode("bl-token", &v, AT), Err(e))
    }
}
#[test]
fn seats_must_be_complete() {
    let mut v = json!({"pages":[{"Success":true,"Data":{"PageNo":1,"PageSize":50,"Total":1,"Items":[{"SeatId":"example","Status":"NORMAL","StartTime":1600000000,"EndTime":1900000000,"EquityList":[{"EquityType":"CREDITS","CycleStartTime":1600000000,"CycleEndTime":1800000000,"CycleTotalValue":80,"CycleSurplusValue":20}]}]}}]});
    assert_eq!(
        round_trip("bl-team", v.clone()).additional["Team"].remaining_percent,
        25.
    );
    v["pages"][0]["Data"]["Total"] = json!(2);
    assert_eq!(decode("bl-team", &v, AT), Err(BAD));
}
#[test]
fn ark_products_do_not_mix() {
    let v = json!({"items":[{"product":"coding-plan","subscribed":true,"periods":[{"label":"session","percent":40}]},{"product":"agent-plan","subscribed":true,"periods":[{"label":"monthly","total":200,"used":10}]}]});
    assert_eq!(
        round_trip("ark-agent", v.clone()).additional["1mo"].remaining_percent,
        95.
    );
    assert_eq!(
        round_trip("ark-coding", v)
            .five_hour
            .unwrap()
            .remaining_percent,
        60.
    );
}
#[tokio::test]
async fn reject_foreign_origin_before_credential_lookup() {
    let mut h = Http::new(Source {
        kind: "glm-cn".into(),
        url: "https://example.org/".into(),
        key_ref: Some("unreachable".into()),
        ..Default::default()
    });
    assert_eq!(h.read_plan().await, Err(AUTH));
    assert!(!h.sent);
}

#[test]
fn explicit_legacy_kimi_and_window_only() {
    let v = json!({"usage":{"used": 4, "limit":100}});
    assert_eq!(
        round_trip("kimi-legacy", v).seven_day.unwrap().used_percent,
        4.
    );
    let v = json!({"limits":[{"window":{"duration":5,"timeUnit":"HOUR"},"detail":{"used":0,"limit":100}}]});
    let r = round_trip("kimi-code", v);
    assert!(r.seven_day.is_none() && r.additional.is_empty());
}
#[test]
fn request_binding_and_auth_schemes() {
    for &(kind, _, url) in PLANS.iter().filter(|p| !plan_cli(p.0)) {
        let mut http = Http::new(Source {
            kind: kind.into(),
            url: url.into(),
            ..Default::default()
        });
        http.preview_key = Some("fixture".into());
        let req = http
            .authorized(reqwest::Method::GET, "")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(req.url().as_str(), url);
        assert_eq!(
            req.headers()["Authorization"],
            if kind == "glm-cn" {
                "fixture"
            } else {
                "Bearer fixture"
            }
        );
        assert!(!req.headers().contains_key("cookie"));
    }
}
#[tokio::test(start_paused = true)]
async fn refresh_backoff_reuses_last_error() {
    let mut h = Http::new(Source {
        kind: "glm-cn".into(),
        url: plan_url("glm-cn").unwrap().into(),
        ..Default::default()
    });
    h.collect().await;
    assert_eq!(h.interval(), Duration::from_secs(120));
    h.on_action("").await;
    h.collect().await;
    assert_eq!(h.interval(), Duration::from_secs(120));
    tokio::time::advance(Duration::from_secs(120)).await;
    h.collect().await;
    assert_eq!(h.interval(), Duration::from_secs(240));
}

#[test]
fn tencent_counts_cst_and_package_expiry() {
    let pkg = json!({"PkgName":"Lite","Status":"Normal","EndTime":"2030-01-01 00:00:00","UsageDetail":{"PerFiveHour":{"Used":1,"Total":3,"UsagePercent":33,"EndTime":"2027-01-15 16:00:00"},"PerWeek":{"Used":0,"Total":100},"PerMonth":{"Used":100,"Total":100}}});
    let wrap = |rows: Value| json!({"Response":{"PkgList":rows}});
    let r = round_trip(
        "tencent-coding",
        wrap(json!([{"PkgName":"Token Plan","PkgType":"lite","Status":"Normal"},pkg])),
    );
    let w = r.five_hour.unwrap();
    assert_eq!(w.resets_at, Some(1800000000));
    assert_eq!(w.remaining_count, Some(2));
    assert_eq!(w.total_count, Some(3));
    assert_eq!(r.seven_day.unwrap().resets_at, None);
    assert_eq!(r.additional["1mo"].remaining_percent, 0.);
    for rows in [
        json!([]),
        json!([{"PkgName":"Token Plan","Status":"Normal"}]),
    ] {
        assert_eq!(decode("tencent-coding", &wrap(rows), AT), Err("no_package"))
    }
    let mut old = pkg.clone();
    old["EndTime"] = json!("2020-01-01 00:00:00");
    assert_eq!(
        decode("tencent-coding", &wrap(json!([old])), AT),
        Err("expired")
    );
    let mut a = pkg.clone();
    let mut b = pkg;
    a["ResourceId"] = json!("other");
    b["ResourceId"] = json!("second");
    b["UsageDetail"]["PerFiveHour"]["Used"] = json!(3);
    let first = round_trip("tencent-coding", wrap(json!([a, b])));
    assert_eq!(first.additional.len(), 6);
    assert_eq!(round_trip("tencent-coding", wrap(json!([b, a]))), first);
    assert!(!serde_json::to_string(&first).unwrap().contains("other"));
}
#[test]
fn tencent_requires_explicit_profile() {
    for p in [
        None,
        Some("default"),
        Some("--other"),
        Some("../trial"),
        Some("a/b"),
        Some(""),
    ] {
        let src = Source {
            kind: "tencent-coding".into(),
            url: plan_url("tencent-coding").unwrap().into(),
            plan_profile: p.map(str::to_owned),
            ..Default::default()
        };
        assert!(!src.valid_plan());
    }
}
