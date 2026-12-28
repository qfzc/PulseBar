//! Shared closed set. CLI entries use a stable service URL for identity only.
use super::Source;
pub const PLANS: &[(&str, &str, &str)] = &[
    (
        "glm-cn",
        "GLM",
        "https://open.bigmodel.cn/api/monitor/usage/quota/limit",
    ),
    (
        "kimi-code",
        "Kimi Code",
        "https://api.kimi.com/coding/v1/usages",
    ),
    (
        "minimax-cn",
        "MiniMax M",
        "https://api.minimax.cn/backend/account/token_plan/remains_percent",
    ),
    (
        "minimax-token",
        "MM Token (old)",
        "https://api.minimaxi.com/v1/token_plan/remains",
    ),
    (
        "minimax-coding",
        "MM Coding (old)",
        "https://api.minimaxi.com/v1/api/openplatform/coding_plan/remains",
    ),
    (
        "kimi-legacy",
        "Kimi (old)",
        "https://api.kimi.com/coding/v1/usages",
    ),
    (
        "bl-coding",
        "BL Coding",
        "https://bailian.console.aliyun.com",
    ),
    ("bl-token", "BL Token", "https://bailian.console.aliyun.com"),
    ("bl-team", "BL Team", "https://dashscope.aliyuncs.com"),
    ("ark-coding", "Ark Coding", "https://open.volcengineapi.com"),
    ("ark-agent", "Ark Agent", "https://open.volcengineapi.com"),
    (
        "tencent-coding",
        "Tencent Cloud",
        "https://hunyuan.tencentcloudapi.com",
    ),
];
pub fn plan_url(kind: &str) -> Option<&'static str> {
    PLANS.iter().find(|p| p.0 == kind).map(|p| p.2)
}
pub fn plan_cli(kind: &str) -> bool {
    kind.starts_with("bl-") || kind.starts_with("ark-") || kind == "tencent-coding"
}
impl crate::Config {
    pub fn duplicate_plan(&self, s: &Source) -> bool {
        plan_cli(&s.kind)
            && self
                .sources
                .iter()
                .take_while(|x| x.name != s.name)
                .any(|x| x.same_cli(s) && !self.disabled.contains(&x.account_id()))
    }
}
impl Source {
    pub fn account_id(&self) -> String {
        format!(
            "{}/{}",
            if plan_url(&self.kind).is_some() {
                "plan"
            } else {
                "ai-proxy"
            },
            self.name
        )
    }
    pub fn same_cli(&self, other: &Self) -> bool {
        plan_cli(&self.kind) && self.kind == other.kind && self.plan_profile == other.plan_profile
    }
    pub fn valid_plan(&self) -> bool {
        plan_url(&self.kind) == Some(&self.url)
            && self.cookie_ref.is_none()
            && self.user_id.is_none()
            && self
                .plan_profile
                .as_deref()
                .map_or(self.kind != "tencent-coding", |p| {
                    plan_cli(&self.kind)
                        && !p.is_empty()
                        && p.len() <= 64
                        && p.as_bytes()[0].is_ascii_alphanumeric()
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                        && (self.kind != "tencent-coding" || !p.eq_ignore_ascii_case("default"))
                })
            && (!plan_cli(&self.kind) || self.key_ref.is_none())
            && self.balance_alert.is_none_or(|n| (0.0..=100.).contains(&n))
            && !self.name.chars().any(char::is_control)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, patch_account};
    #[test]
    fn allowlist_and_pin_migration() {
        let raw = "future=7 # keep\ntray=['@quota:MCP:plan/A','@quota:7d:plan/B']\ndisabled=['plan/A']\n[[sources]]\nname='A'\nkind='glm-cn'\nurl='https://open.bigmodel.cn/api/monitor/usage/quota/limit'\n";
        assert!(Config::parse(&raw.replace("open.bigmodel.cn", "example.org")).is_none());
        assert!(Config::parse(&format!("{raw}balance_alert = 101.0")).is_none());
        assert!(Config::parse(&format!("{raw}cookie_ref = 'blocked'")).is_none());
        let mut c = Config::parse(raw).unwrap();
        let mut doc = raw.parse().unwrap();
        let old = c.sources[0].clone();
        let changed = Source {
            name: "A:2".into(),
            ..old.clone()
        };
        patch_account(&mut doc, &mut c, Some(&old), Some(&changed)).unwrap();
        assert_eq!(c.tray[0], "@quota:MCP:plan/A:2");
        assert_eq!(c.disabled[0], "plan/A:2");
        c.sources[0] = changed.clone();
        patch_account(&mut doc, &mut c, Some(&changed), None).unwrap();
        assert_eq!(c.tray, ["@quota:7d:plan/B"]);
        assert!(c.disabled.is_empty());
        assert!(doc.to_string().contains("future=7 # keep"));
    }
}
