use pulsebar_core::{Config, i18n};
#[test]
fn reload_language() {
    if std::env::var_os("PULSEBAR_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("PULSEBAR_TEST_CHILD", "1")
                .env("PULSEBAR_HOME", dir.path())
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let file = pulsebar_core::root().join("config.toml");
    std::fs::write(&file,"tray=['sys-core','@memory']\npanel_order=['@memory','sys-core']\n[appearance]\nlight=true # keep").unwrap();
    let old = Config::read().unwrap();
    assert!(old.appearance.language.is_empty());
    Config::edit(|c| c.codex_reset_forecast = true).unwrap();
    for (language, label) in [("zh-CN", "每周"), ("en", "Weekly")] {
        Config::edit(|c| c.appearance.language = language.into()).unwrap();
        let new = Config::read().unwrap();
        assert_eq!(new.appearance.language, language);
        assert!(new.codex_reset_forecast);
        assert!(i18n::select(&new.appearance.language));
        assert_eq!(i18n::tr("Weekly"), label);
        assert_eq!(
            i18n::msg("Extra reset by {}", &["08:05"]),
            if language == "en" {
                "Extra reset by 08:05"
            } else {
                "08:05 前额外重置"
            }
        );
        assert_eq!(i18n::card_text("external/example", "Weekly"), "Weekly");
        assert_eq!(
            i18n::msg("{} · Today", &["Demo {}"]),
            if language == "en" {
                "Demo {} · Today"
            } else {
                "Demo {} · 今日"
            }
        );
        assert_eq!(old.tray, new.tray);
        assert_eq!(old.panel_order, new.panel_order);
        assert!(std::fs::read_to_string(&file).unwrap().contains("# keep"));
    }
}
