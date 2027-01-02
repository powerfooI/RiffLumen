#![cfg(all(windows, feature = "terminal"))]

use std::{fs, process::Command};

#[test]
fn import_uses_local_app_data_and_respects_older_libraries_and_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("音乐 工作室");
    let local = profile.join("AppData").join("Local");
    let old = profile.join(".local").join("share").join("rifflumen");
    let pack = dir.path().join("吉他 Pack");
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rifflumen"));
        cmd.env_remove("HOME")
            .env_remove("RIFFLUMEN_HOME")
            .env_remove("XDG_DATA_HOME")
            .env("USERPROFILE", &profile)
            .env("LOCALAPPDATA", &local);
        cmd
    };
    let packed = cli()
        .args(["--strike", "--pack"])
        .arg(&pack)
        .output()
        .unwrap();
    assert!(packed.status.success(), "{packed:?}");
    let import = |cmd: &mut Command, root: &std::path::Path| {
        let result = cmd.arg("--import").arg(&pack).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(fs::read_dir(root.join("presets")).unwrap().count(), 1);
    };
    fs::create_dir_all(&old).unwrap();
    import(&mut cli(), &old);
    assert!(!local.join("rifflumen").exists());
    fs::rename(&old, profile.join("backup")).unwrap();
    import(&mut cli(), &local.join("rifflumen"));
    let custom = profile.join("自选");
    import(cli().env("RIFFLUMEN_HOME", &custom), &custom);
    let explicit = profile.join("单独");
    import(
        cli()
            .env("RIFFLUMEN_HOME", &custom)
            .arg("--home")
            .arg(&explicit),
        &explicit,
    );
}
