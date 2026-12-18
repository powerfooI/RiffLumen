#![cfg(feature = "terminal")]

use std::{
    fs,
    process::{Command, Output},
};

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rifflumen"));
    cmd.env_remove("RIFFLUMEN_LANG");
    cmd
}

fn help(language: Option<&str>, args: &[&str]) -> String {
    let mut cmd = cli();
    if let Some(lang) = language {
        cmd.env("RIFFLUMEN_LANG", lang);
    }
    let output = cmd.args(args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("F6") && text.contains("RIFFLUMEN_LANG"));
    text
}

#[test]
fn language_flag_overrides_environment_and_english_default() {
    let en = help(None, &["--help"]);
    let zh = help(Some("zh_CN.UTF-8"), &["-h"]);
    assert!(en.contains("Guitar and bass"));
    assert!(zh.contains("吉他与贝斯"));
    assert_eq!(help(Some("zh"), &["--lang", "EN-us", "--help"]), en);
    assert_eq!(help(Some("en"), &["--help", "--lang=zh-CN"]), zh);
    assert_eq!(help(Some("invalid"), &["--help"]), en);
}

fn failure(args: &[&str]) -> String {
    let Output { status, stderr, .. } = cli().args(args).output().unwrap();
    assert!(!status.success());
    String::from_utf8(stderr).unwrap()
}

#[test]
fn localized_command_line_errors() {
    assert!(failure(&["--lang", "fr"]).contains("Unsupported language"));
    assert!(failure(&["--lang"]).contains("requires a value"));
    assert!(failure(&["--rate", "123"]).contains("Choose 44100"));
    assert!(failure(&["--lang", "zh", "--rate", "123"]).contains("请选择 44100"));
    assert!(failure(&["--lang", "zh", "--gain", "61"]).contains("--gain 需要"));
    assert!(failure(&["--lang=zh", "--rate", "x"]).contains("请选择 44100"));
    assert!(failure(&["--lang=zh", "--buffer", "7"]).contains("请选择 64"));
}

#[test]
fn language_does_not_change_preset_files() {
    let root = std::env::temp_dir().join(format!("rifflumen-lang-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let export = |lang: &str| {
        let file = root.join(format!("{lang}.json"));
        let output = cli()
            .args(["--lang", lang, "--strike", "--export-preset"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let bytes = fs::read(&file).unwrap();
        fs::remove_file(file).unwrap();
        bytes
    };
    assert_eq!(export("en"), export("zh"));
    fs::remove_dir(root).unwrap();
}
