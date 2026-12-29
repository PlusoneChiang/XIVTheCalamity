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
    let update = json!({"gamePath":"", "wine":{"gameModeLoaderEnabled":false}});
    validate_global_update(&update).unwrap();
    save_global_update(root, update).unwrap();
    assert_eq!(
        load(root, "default").unwrap()["wine"]["gameModeLoaderEnabled"],
        false
    );
    assert!(
        validate_global_update(&json!({"gamePath":"", "wine":{"gameModeLoaderEnabled":"false"}}))
            .is_err()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn wine_runtime_is_global_and_independent_of_test_mode() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    create_profile(root, "Raid", false).unwrap();
    write(
        &profile_dir(root, "Raid").unwrap().join("config.json"),
        &json!({"wine":{"runtime":"ffxiv-wine-12.0-rc3-arm64ec"}}),
    )
    .unwrap();
    assert_eq!(
        load(root, "Raid").unwrap()["wine"]["runtime"],
        "ffxiv-wine-12.0-rc3-x86_64"
    );

    let update = json!({"gamePath":"", "developmentMode":false, "wine":{"runtime":"ffxiv-wine-12.0-rc3-arm64ec","maxFramerate":120}});
    validate_global_update(&update).unwrap();
    save_global_update(root, update).unwrap();
    for profile in ["default", "Raid"] {
        assert_eq!(
            load(root, profile).unwrap()["wine"]["runtime"],
            "ffxiv-wine-12.0-rc3-arm64ec"
        );
    }

    save_global_update(root, json!({"gamePath":"", "developmentMode":true})).unwrap();
    let saved = save_global_update(root, json!({"gamePath":"", "developmentMode":false})).unwrap();
    assert_eq!(saved["wine"]["runtime"], "ffxiv-wine-12.0-rc3-arm64ec");
    assert_eq!(saved["wine"]["maxFramerate"], 120);
    assert_eq!(
        load(root, "Raid").unwrap()["wine"]["runtime"],
        "ffxiv-wine-12.0-rc3-arm64ec"
    );
    assert!(
        validate_global_update(&json!({"gamePath":"", "wine":{"runtime":"arbitrary-url"}}))
            .is_err()
    );

    for (legacy, expected) in [
        ("ffxiv-wine-11.23-x86_64", "ffxiv-wine-12.0-rc3-x86_64"),
        ("ffxiv-wine-11.23-arm64ec", "ffxiv-wine-12.0-rc3-arm64ec"),
        ("winecx-11.17", "ffxiv-wine-12.0-rc3-x86_64"),
        ("winecx-12.0-rc1-x86_64", "ffxiv-wine-12.0-rc3-x86_64"),
        ("winecx-12.0-rc1-arm64ec", "ffxiv-wine-12.0-rc3-arm64ec"),
    ] {
        write(
            &root.join("global.json"),
            &json!({"developmentMode":false,"wine":{"runtime":legacy}}),
        )
        .unwrap();
        assert_eq!(load(root, "Raid").unwrap()["wine"]["runtime"], expected);
    }
}

#[test]
fn closing_test_mode_clears_both_prerelease_channels() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    create_profile(root, "Raid", false).unwrap();
    for name in ["default", "Raid"] {
        let file = profile_dir(root, name).unwrap().join("config.json");
        write(
            &file,
            &json!({"dalamud":{"enabled":true,"useLatestPreRelease":true}}),
        )
        .unwrap();
        assert_eq!(
            load(root, name).unwrap()["dalamud"]["useLatestPreRelease"],
            false
        );
    }

    let update = |mode| json!({"gamePath":"", "developmentMode":mode, "enablePreRelease":true});
    save_global_update(root, update(true)).unwrap();
    assert_eq!(
        load(root, "Raid").unwrap()["dalamud"]["useLatestPreRelease"],
        true
    );
    assert_eq!(global(root).unwrap()["enablePreRelease"], true);
    let mut saved = save_global_update(root, update(false)).unwrap();
    assert_eq!(saved["enablePreRelease"], false);
    saved["developmentMode"] = json!(true);
    save_global_update(root, saved).unwrap();

    for name in ["default", "Raid"] {
        let config = load(root, name).unwrap();
        assert_eq!(config["dalamud"]["useLatestPreRelease"], false);
        assert_eq!(config["dalamud"]["enabled"], true);
        assert_eq!(config["launcher"]["enablePreRelease"], false);
    }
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
            "launcher":{"theme":"light"},
            "dalamud":{"pluginRepoUrl":"custom"}
        }),
        true,
    )
    .unwrap();
    let saved = save_profile_update(root, "default", update, true).unwrap();
    assert_eq!(saved["launcher"]["theme"], "light");
    assert_eq!(saved["wine"]["maxFramerate"], 120);
    assert_eq!(saved["dalamud"]["pluginRepoUrl"], MANAGED_PLUGIN_REPO_URL);
    assert_eq!(
        read(&file).unwrap().unwrap()["dalamud"]["pluginRepoUrl"],
        MANAGED_PLUGIN_REPO_URL
    );
    assert!(
        validate_global_update(&json!({"gamePath":"", "wine":{"nativeResolution":"true"}}))
            .is_err()
    );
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
    let stored = read(&file).unwrap().unwrap();
    assert!(stored.get("wine").is_none());
    assert!(stored.get("protonGe").is_none());
}

#[test]
fn compatibility_settings_fall_back_to_legacy_profiles_until_saved_globally() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let default_file = root.join("config.json");
    write(
        &default_file,
        &json!({"wine":{"maxFramerate":60}, "protonGe":{"fsyncEnabled":true}}),
    )
    .unwrap();
    create_profile(root, "Raid", false).unwrap();
    let raid_file = profile_dir(root, "Raid").unwrap().join("config.json");
    write(
        &raid_file,
        &json!({"wine":{"maxFramerate":120, "useHomeAlias":true}, "protonGe":{"fsyncEnabled":false}}),
    )
    .unwrap();
    let initial_global = json!({
        "gamePath":"", "developmentMode":false, "enablePreRelease":false, "showDalamudTab":false
    });
    write(&root.join("global.json"), &initial_global).unwrap();

    let mut update = load(root, "Raid").unwrap();
    assert_eq!(update["wine"]["maxFramerate"], 120);
    assert_eq!(update["protonGe"]["fsyncEnabled"], false);
    update["launcher"]["description"] = json!("Raid");
    let saved = save_profile_update(
        root,
        "Raid",
        validate_profile_update(&update, false).unwrap(),
        false,
    )
    .unwrap();
    assert_eq!(saved["wine"]["maxFramerate"], 120);
    let mut expected_global = initial_global;
    expected_global["gameSetupDeferred"] = json!(false);
    assert_eq!(global(root).unwrap(), expected_global);

    let global_update = json!({
        "gamePath":"", "wine":{"maxFramerate":90}, "protonGe":{"fsyncEnabled":false}
    });
    validate_global_update(&global_update).unwrap();
    save_global_update(root, global_update).unwrap();
    save_global_update(root, json!({"gamePath":"", "developmentMode":true})).unwrap();

    for profile in ["default", "Raid"] {
        switch(root, profile).unwrap();
        let current = load(root, &active(root).unwrap()).unwrap();
        assert_eq!(current["wine"]["maxFramerate"], 90);
        assert!(current["wine"].get("useHomeAlias").is_none());
        assert_eq!(current["protonGe"]["fsyncEnabled"], false);
        assert_eq!(current["launcher"]["developmentMode"], true);
    }
    assert_eq!(
        read(&raid_file).unwrap().unwrap()["wine"]["maxFramerate"],
        120
    );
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

#[test]
fn deferred_game_setup_survives_settings_saves_until_a_path_is_selected() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    assert_eq!(global(root).unwrap()["gameSetupDeferred"], false);
    let deferred = json!({"gamePath":"", "gameSetupDeferred":true});
    validate_global_update(&deferred).unwrap();
    save_global_update(root, deferred).unwrap();
    save_global_update(root, json!({"gamePath":"", "developmentMode":true})).unwrap();
    let profile = active(root).unwrap();
    let config = load(root, &profile).unwrap();
    assert_eq!(config["game"]["gamePath"], "");
    assert_eq!(config["game"]["gameSetupDeferred"], true);
    let installed = json!({"gamePath":root, "gameSetupDeferred":true});
    validate_global_update(&installed).unwrap();
    save_global_update(root, installed).unwrap();
    assert_eq!(
        load(root, &profile).unwrap()["game"]["gameSetupDeferred"],
        false
    );
    assert!(validate_global_update(&json!({"gamePath":"", "gameSetupDeferred":"true"})).is_err());
}

#[test]
fn legacy_launcher_preview_requires_test_mode() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("global.json"),
        &json!({"gamePath":"","developmentMode":false,"enablePreRelease":true}),
    )
    .unwrap();
    assert_eq!(global(root).unwrap()["enablePreRelease"], false);
    assert_eq!(
        load(root, "default").unwrap()["launcher"]["enablePreRelease"],
        false
    );
}
