use serde_json::json;

use super::{settings::MANAGED_PLUGIN_REPO_URL, *};

#[test]
fn dalamud_toggle_updates_active_profile_and_global_tab() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    write(
        &root.join("config.json"),
        &json!({"dalamud":{"enabled":true}}),
    )
    .unwrap();
    create_profile(root, "Raid", false).unwrap();
    switch(root, "Raid").unwrap();
    let profile = profile_dir(root, "Raid").unwrap();
    write(
        &profile.join("config.json"),
        &json!({"game":{"gamePath":"/game"},"dalamud":{"safeMode":true},"wineCompat":{"leftOptionIsAlt":true}}),
    )
    .unwrap();

    for enabled in [true, false] {
        let updated = set_dalamud_enabled(root, enabled).unwrap();
        assert_eq!(updated["launcher"]["showDalamudTab"], enabled);
        assert_eq!(global(root).unwrap()["showDalamudTab"], enabled);
        assert_eq!(global(root).unwrap()["gamePath"], "/game");
        let saved = load(root, "Raid").unwrap();
        assert_eq!(saved["dalamud"]["enabled"], enabled);
        assert_eq!(saved["dalamud"]["safeMode"], true);
        assert_eq!(saved["wineCompat"]["leftOptionIsAlt"], true);
        assert_eq!(load(root, "default").unwrap()["dalamud"]["enabled"], true);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_game_mode_loader_defaults_on_and_can_be_disabled() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let file = root.join("config.json");
    for old_config in [json!({}), json!({"wine":null})] {
        write(&file, &old_config).unwrap();
        assert_eq!(
            load(root, "default").unwrap()["wine"]["gameModeLoaderEnabled"],
            true
        );
    }
    let update =
        validate_profile_update(&json!({"wine":{"gameModeLoaderEnabled":false}}), false).unwrap();
    save_profile_update(root, "default", update, false).unwrap();
    assert_eq!(
        load(root, "default").unwrap()["wine"]["gameModeLoaderEnabled"],
        false
    );
    assert!(
        validate_profile_update(&json!({"wine":{"gameModeLoaderEnabled":"false"}}), false).is_err()
    );
}

#[test]
fn patch_preserves_omitted_fields_and_rejects_invalid_changes() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let file = profile_dir(root, "default").unwrap().join("config.json");
    write(
        &file,
        &json!({"wine":{"maxFramerate":120}, "dalamud":{"pluginRepoUrl":"legacy"}}),
    )
    .unwrap();
    let update = validate_profile_update(
        &json!({
            "wine":{"nativeResolution":true},
            "dalamud":{"pluginRepoUrl":"custom"}
        }),
        true,
    )
    .unwrap();
    let saved = save_profile_update(root, "default", update, true).unwrap();
    assert_eq!(saved["wine"]["nativeResolution"], true);
    assert_eq!(saved["wine"]["maxFramerate"], 120);
    assert_eq!(saved["dalamud"]["pluginRepoUrl"], MANAGED_PLUGIN_REPO_URL);
    assert_eq!(
        read(&file).unwrap().unwrap()["dalamud"]["pluginRepoUrl"],
        MANAGED_PLUGIN_REPO_URL
    );
    assert!(validate_profile_update(&json!({"wine":{"nativeResolution":"true"}}), true).is_err());
    assert!(validate_profile_update(&json!({"game":{"gamePath":"/new"}}), true).is_err());
    assert!(validate_profile_update(&json!({"launcher":{"developmentMode":true}}), true).is_err());
}

#[test]
fn profile_put_accepts_game_path_echo_without_changing_legacy_global_value() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let file = profile_dir(root, "default").unwrap().join("config.json");
    write(
        &file,
        &json!({"game":{"gamePath":"/original"},"dalamud":{"pluginRepoUrl":"old"}}),
    )
    .unwrap();
    assert_eq!(
        load(root, "default").unwrap()["dalamud"]["pluginRepoUrl"],
        MANAGED_PLUGIN_REPO_URL
    );
    let update = validate_profile_update(
        &json!({
            "game":{"gamePath":"/ignored","region":"TraditionalChinese"},
            "launcher":{"theme":"dark"},
            "wine":{"fsyncEnabled":true,"metalFxSpatialFactor":2.0},
            "protonGe":{"wineAlsaChannels":null,"extraEnvironmentVariables":{"WINEDEBUG":"-all"}},
            "discordRpc":{},
            "dalamud":{"pluginRepoUrl":""}
        }),
        false,
    )
    .unwrap();
    let saved = save_profile_update(root, "default", update, false).unwrap();
    assert_eq!(saved["game"]["gamePath"], "/original");
    assert_eq!(saved["dalamud"]["pluginRepoUrl"], MANAGED_PLUGIN_REPO_URL);
    assert_eq!(global(root).unwrap()["gamePath"], "/original");
}

#[test]
fn global_values_override_profile_and_paths_stay_in_root() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    write(
        &profile_dir(root, "test").unwrap().join("config.json"),
        &json!({"game":{"gamePath":"old"},"launcher":{"description":"test"}}),
    )
    .unwrap();
    write(
        &root.join("global.json"),
        &json!({"gamePath":"new","developmentMode":true}),
    )
    .unwrap();
    switch(root, "test").unwrap();
    let config = load(root, &active(root).unwrap()).unwrap();
    assert_eq!(config["game"]["gamePath"], "new");
    assert_eq!(config["launcher"]["description"], "test");
    assert!(profile_dir(root, "../test").is_err());
    write(
        &root.join("ffxivConfig").join("test.json"),
        &json!({"test":true}),
    )
    .unwrap();
    create_profile(root, "copied", true).unwrap();
    let copied = profile_dir(root, "copied")
        .unwrap()
        .join("ffxivConfig/test.json");
    assert_eq!(read(&copied).unwrap(), Some(json!({"test":true})));
}
