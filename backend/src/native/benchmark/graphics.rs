use cpui::Ui;
use serde_json::{Value, json};

enum Control {
    Number(u64, u64),
    Choice(u64, &'static [&'static str]),
}
type Field = (&'static str, &'static str, Control);

const GROUPS: &[(&str, &[Field])] = &[
    (
        "顯示",
        &[
            (
                "SCREENMODE_DX11",
                "顯示模式",
                Control::Choice(0, &["視窗化", "全螢幕", "無邊框視窗"]),
            ),
            (
                "SCREENWIDTH_DX11",
                "寬度（像素）",
                Control::Number(640, 16384),
            ),
            (
                "SCREENHEIGHT_DX11",
                "高度（像素）",
                Control::Number(480, 16384),
            ),
        ],
    ),
    (
        "解析度與升頻",
        &[
            (
                "GraphicsRezoUpscaleType",
                "升頻技術",
                Control::Choice(0, &["AMD FSR", "NVIDIA DLSS（需相容 GPU）"]),
            ),
            (
                "GraphicsRezoScale",
                "渲染比例（%）",
                Control::Number(50, 100),
            ),
            (
                "DynamicRezoType",
                "動態解析度",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "DynamicRezoThreshold",
                "動態解析度啟用條件",
                Control::Choice(0, &["一律啟用", "低於 30 FPS", "低於 60 FPS"]),
            ),
        ],
    ),
    (
        "圖形品質",
        &[
            (
                "AntiAliasing_DX11",
                "反鋸齒",
                Control::Choice(0, &["關閉", "FXAA", "TSCMAA + 鏡頭抖動", "TSCMAA"]),
            ),
            (
                "ReflectionType_DX11",
                "即時反射",
                Control::Choice(0, &["關閉", "標準", "高", "最高"]),
            ),
            (
                "LodType_DX11",
                "遠景細節簡化（LOD）",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "GrassEnableDynamicInterference",
                "草地動態互動",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "TranslucentQuality_DX11",
                "半透明物件品質",
                Control::Choice(0, &["標準", "高"]),
            ),
            (
                "GrassQuality_DX11",
                "草地品質",
                Control::Choice(0, &["關閉", "標準", "高", "最高"]),
            ),
            (
                "CloudQuality",
                "雲層品質",
                Control::Choice(0, &["標準", "高", "最高"]),
            ),
            (
                "ParallaxOcclusion_DX11",
                "視差遮蔽對映",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "Tessellation_DX11",
                "曲面細分",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "GlareRepresentation_DX11",
                "眩光表現",
                Control::Choice(0, &["標準", "高"]),
            ),
        ],
    ),
    (
        "陰影品質",
        &[
            (
                "ShadowVisibilityTypeSelf_DX11",
                "自身角色陰影",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "ShadowVisibilityTypeOther_DX11",
                "其他角色陰影",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "ShadowLOD_DX11",
                "陰影細節簡化（LOD）",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "ShadowBgLOD",
                "背景陰影細節簡化（LOD）",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "ShadowTextureSizeType_DX11",
                "陰影貼圖解析度",
                Control::Choice(0, &["512", "1024", "2048"]),
            ),
            (
                "ShadowCascadeCountType_DX11",
                "陰影級聯",
                Control::Choice(0, &["低", "中", "高"]),
            ),
            (
                "ShadowSoftShadowType_DX11",
                "陰影柔化",
                Control::Choice(0, &["關閉", "弱", "強"]),
            ),
            (
                "ShadowLightValidType",
                "光源陰影",
                Control::Choice(0, &["關閉", "標準", "高"]),
            ),
        ],
    ),
    (
        "材質與物理運算",
        &[
            (
                "TextureRezoType",
                "材質解析度",
                Control::Choice(0, &["標準", "高"]),
            ),
            (
                "TextureAnisotropicQuality_DX11",
                "非等向性過濾倍率",
                Control::Choice(0, &["4×", "8×", "16×"]),
            ),
            (
                "PhysicsTypeSelf_DX11",
                "自身角色物理運算",
                Control::Choice(0, &["關閉", "標準", "高"]),
            ),
            (
                "PhysicsTypeOther_DX11",
                "其他角色物理運算",
                Control::Choice(0, &["關閉", "標準", "高"]),
            ),
        ],
    ),
    (
        "畫面特效",
        &[
            (
                "Vignetting_DX11",
                "暗角",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "RadialBlur_DX11",
                "放射狀模糊",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
            (
                "SSAO_DX11",
                "環境遮蔽",
                Control::Choice(
                    0,
                    &[
                        "關閉",
                        "弱",
                        "強",
                        "HBAO+ 標準",
                        "HBAO+ 品質",
                        "GTAO 標準",
                        "GTAO 品質",
                    ],
                ),
            ),
            ("Glare_DX11", "眩光", Control::Choice(1, &["標準", "高"])),
            (
                "DistortionWater_DX11",
                "水面扭曲",
                Control::Choice(0, &["關閉", "標準", "高"]),
            ),
            (
                "DepthOfField_DX11",
                "景深",
                Control::Choice(0, &["關閉", "開啟"]),
            ),
        ],
    ),
];

pub(super) fn label(key: &str) -> &str {
    GROUPS
        .iter()
        .flat_map(|(_, fields)| *fields)
        .find_map(|(field, label, _)| (*field == key).then_some(*label))
        .unwrap_or(key)
}

pub(super) fn show(ui: &mut Ui<'_>, data: &mut Value, editable: bool, english: bool) {
    ui.column().w_fill().pr(10).gap(8).children(|ui| {
        if let Some(width) = data["desktopSize"]["width"].as_u64()
            && let Some(height) = data["desktopSize"]["height"].as_u64()
        {
            ui.text(format!(
                "{} {width} × {height}",
                localize("桌面解析度", english)
            ));
        }
        let presets = [
            (0, localize("最高品質", english)),
            (1, localize("高品質（桌上型電腦）", english)),
            (2, localize("高品質（筆記型電腦）", english)),
            (3, localize("標準品質（桌上型電腦）", english)),
            (4, localize("標準品質（筆記型電腦）", english)),
            (5, localize("自訂", english)),
        ];
        let mut selected = data["presets"]
            .as_array()
            .and_then(|presets| {
                presets.iter().position(|preset| {
                    preset.as_object().is_some_and(|fields| {
                        fields.iter().all(|(key, value)| {
                            key == "GraphicsRezoUpscaleType" || data["settings"][key] == *value
                        })
                    })
                })
            })
            .unwrap_or(5);
        ui.text(localize("畫質預設", english));
        if ui
            .select(&mut selected, &presets)
            .w_fill()
            .disabled(!editable)
            .changed()
            && let Some(preset) = data["presets"][selected].as_object().cloned()
        {
            for (key, value) in preset {
                if key != "GraphicsRezoUpscaleType" {
                    data["settings"][key] = value;
                }
            }
        }
        for (group, fields) in GROUPS {
            ui.heading(localize(group, english));
            for (key, label, control) in *fields {
                let mut value = data["settings"][key].as_u64().unwrap_or_default();
                let active = editable
                    && (!matches!(*key, "SCREENWIDTH_DX11" | "SCREENHEIGHT_DX11")
                        || data["settings"]["SCREENMODE_DX11"] != 2);
                ui.text(localize(label, english));
                let changed = match control {
                    Control::Number(lo, hi) => ui
                        .number_input(&mut value, *lo..=*hi)
                        .disabled(!active)
                        .changed(),
                    Control::Choice(first, options) => {
                        let list: Vec<_> = options
                            .iter()
                            .enumerate()
                            .map(|(index, name)| (index as u64 + first, localize(name, english)))
                            .collect();
                        ui.select(&mut value, &list)
                            .w_fill()
                            .disabled(!active)
                            .changed()
                    }
                };
                if changed {
                    data["settings"][key] = json!(value);
                }
            }
        }
    });
}

pub(super) fn localize(text: &str, english: bool) -> &str {
    if !english {
        return text;
    }
    match text {
        "AMD FSR" => "AMD FSR",
        "FXAA" => "FXAA",
        "GTAO 品質" => "GTAO Quality",
        "GTAO 標準" => "GTAO Standard",
        "HBAO+ 品質" => "HBAO+ Quality",
        "HBAO+ 標準" => "HBAO+ Standard",
        "NVIDIA DLSS（需相容 GPU）" => "NVIDIA DLSS (compatible GPU required)",
        "TSCMAA" => "TSCMAA",
        "TSCMAA + 鏡頭抖動" => "TSCMAA + Camera Jitter",
        "一律啟用" => "Always",
        "中" => "Medium",
        "低" => "Low",
        "低於 30 FPS" => "Below 30 FPS",
        "低於 60 FPS" => "Below 60 FPS",
        "儲存圖形設定" => "Save graphics settings",
        "光源陰影" => "Light Source Shadows",
        "全螢幕" => "Fullscreen",
        "其他角色物理運算" => "Other Character Physics",
        "其他角色陰影" => "Other Character Shadows",
        "動態解析度" => "Dynamic Resolution",
        "動態解析度啟用條件" => "Dynamic Resolution Threshold",
        "升頻技術" => "Upscaling",
        "半透明物件品質" => "Translucency Quality",
        "即時反射" => "Reflections",
        "反鋸齒" => "Anti-Aliasing",
        "圖形品質" => "Graphics Quality",
        "寬度（像素）" => "Width (px)",
        "弱" => "Weak",
        "強" => "Strong",
        "放射狀模糊" => "Radial Blur",
        "景深" => "Depth of Field",
        "暗角" => "Vignetting",
        "曲面細分" => "Tessellation",
        "最高" => "Maximum",
        "最高品質" => "Maximum",
        "材質與物理運算" => "Textures and Physics",
        "材質解析度" => "Texture Resolution",
        "標準" => "Standard",
        "標準品質（桌上型電腦）" => "Standard (Desktop)",
        "標準品質（筆記型電腦）" => "Standard (Laptop)",
        "水面扭曲" => "Water Distortion",
        "渲染比例（%）" => "Render Scale (%)",
        "無邊框視窗" => "Borderless Window",
        "環境遮蔽" => "Ambient Occlusion",
        "畫質預設" => "Graphics Preset",
        "畫面特效" => "Visual Effects",
        "眩光" => "Glare",
        "眩光表現" => "Glare Rendering",
        "背景陰影細節簡化（LOD）" => "Background Shadow LOD",
        "自訂" => "Custom",
        "自身角色物理運算" => "Own Character Physics",
        "自身角色陰影" => "Own Character Shadows",
        "草地動態互動" => "Grass Interaction",
        "草地品質" => "Grass Quality",
        "視差遮蔽對映" => "Parallax Occlusion",
        "視窗化" => "Windowed",
        "解析度與升頻" => "Resolution and Upscaling",
        "遠景細節簡化（LOD）" => "Level of Detail (LOD)",
        "還原預設值" => "Reset to Defaults",
        "開啟" => "On",
        "關閉" => "Off",
        "陰影品質" => "Shadows",
        "陰影柔化" => "Soft Shadows",
        "陰影級聯" => "Shadow Cascades",
        "陰影細節簡化（LOD）" => "Shadow LOD",
        "陰影貼圖解析度" => "Shadow Texture Resolution",
        "雲層品質" => "Cloud Quality",
        "非等向性過濾倍率" => "Anisotropic Filtering Level",
        "顯示" => "Display",
        "顯示模式" => "Display Mode",
        "高" => "High",
        "高品質（桌上型電腦）" => "High (Desktop)",
        "高品質（筆記型電腦）" => "High (Laptop)",
        "高度（像素）" => "Height (px)",
        _ => text,
    }
}

#[test]
fn fields_match_backend_graphics_contract() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("game")).unwrap();
    for name in ["ffxiv-evercold-bench.exe", "game/ffxiv_dx11.exe"] {
        std::fs::write(dir.path().join(name), []).unwrap();
    }
    let info = xivthecalamity::game::benchmark::graphics(dir.path(), None, None).unwrap();
    let data = info["settings"].as_object().unwrap();
    assert_eq!(
        data.len(),
        GROUPS.iter().map(|(_, fields)| fields.len()).sum::<usize>()
    );
    for (key, _, control) in GROUPS.iter().flat_map(|(_, fields)| *fields) {
        let value = data[*key].as_u64().unwrap();
        let valid = match control {
            Control::Number(first, last) => (*first..=*last).contains(&value),
            Control::Choice(first, choices) => {
                (*first..*first + choices.len() as u64).contains(&value)
            }
        };
        assert!(valid, "{key} = {value}");
    }
}
