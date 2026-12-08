/**
 * Internationalization (i18n) Module
 * Supports: Traditional Chinese (zh-TW), English (en-US)
 */

const translations = {
  'zh-TW': {
    // Application
    'app.title': 'XIVTheCalamity',
    'app.subtitle': 'Final Fantasy XIV 跨平台啟動器',
    
    // Buttons
    'button.launch': '🎮 啟動遊戲',
    'button.settings': '設定',
    'button.cancel': '取消',
    'button.confirm': '確認',
    'button.save': '儲存',
    'button.apply': '套用',
    'button.ok': '確定',
    'dialog.notice': '通知',
    'dialog.warning': '警告',
    'dialog.error': '錯誤',
    'button.close': '關閉',
    'button.minimize': '最小化',
    'button.maximize': '最大化',
    'button.select': '選擇',
    'button.create': '建立',
    'button.yes': '是',
    'button.no': '否',
    'button.relogin': '🔄 重新登入',
    'button.delete': '刪除',
    // Account
    'account.login': '登入',
    'account.logout': '登出',
    'account.username': '使用者名稱',
    'account.password': '密碼',
    'account.otp': '一次性密碼',
    'account.remember': '記住帳號',
    'account.management': '帳號管理',
    'account.no_saved': '尚無儲存的帳號',
    'account.delete_confirm': '確定要刪除帳號 {email} 嗎？',
    
    // Game
    'game.launching': '正在啟動遊戲...',
    'game.running': '遊戲執行中',
    'game.stopped': '遊戲已停止',
    
    // Progress (Environment Initialization)
    'progress.checking_wine': '檢查 Wine 狀態',
    'progress.checking_rosetta': '檢查 Rosetta 狀態',
    'progress.downloading_wine': '下載 Wine 中',
    'progress.extracting_wine': '解壓縮 Wine',
    'progress.installing_wine': '安裝 Wine',
    'progress.extracting': '解壓縮中',
    'progress.wine_ready': 'Wine 已就緒',
    'progress.wine_downloaded': 'Wine 下載完成',
    'progress.initializing_prefix': '初始化 Wine Prefix',
    'progress.init_wine_prefix': '初始化 Wine Prefix',
    'progress.prefix_initialized': 'Wine Prefix 已就緒',
    'progress.installing_dlls': '安裝 DXVK 動態庫',
    'progress.checking_dxvk': '檢查 DXVK',
    'progress.environment_ready': '環境已就緒',
    'progress.detecting_distro': '偵測作業系統版本',
    
    // Update & Patch Progress
    'progress.checking_updates': '檢查遊戲更新',
    'progress.up_to_date': '遊戲已是最新版本',
    'progress.downloading_patches': '下載更新檔',
    'progress.download_started': '開始下載',
    'progress.downloading': '下載中',
    'progress.download_complete': '下載完成',
    'progress.installing': '安裝中',
    'progress.installing_graphics': '安裝圖形驅動',
    'progress.all_complete': '全部完成',
    'progress.download_error': '下載錯誤',
    'progress.install_error': '安裝錯誤',
    'progress.check_failed': '檢查失敗',
    
    // Error Messages
    'error.wine_download_failed': 'Wine 下載失敗',
    'error.wine_arm64ec_unsupported': 'Wine ARM64EC 需要搭載 Apple 晶片並執行 macOS 27 或更新版本的 Mac。',
    'error.rosetta_required': '目前的 Wine 需要 Rosetta 2，但此 Mac 尚未安裝 Rosetta。\n\n請開啟「終端機」，執行以下指令並依照畫面指示完成安裝：\nsoftwareupdate --install-rosetta\n\n安裝完成後，請完全結束並重新啟動 XIVTheCalamity。',
    'error.dxvk_download_failed': 'DXVK 下載失敗',
    
    // Update
    'update.checking': '檢查更新中...',
    'update.available': '有可用的更新',
    'update.downloading': '下載中...',
    'update.installing': '安裝中...',
    'update.completed': '更新完成',
    
    // Settings
    'settings.title': '設定',
    'settings.save_success': '設定已儲存',
    'settings.save_failed': '儲存失敗',
    'settings.load_failed': '載入設定失敗',
    'settings.applying': '正在套用設定...',
    'settings.apply_wine_failed': 'Wine 設定套用失敗',
    
    // Settings tabs
    'settings.tab.global': '全域',
    'settings.tab.general': '一般',
    'settings.game_setup.title': '遊戲目錄設定',
    'settings.game_setup.description': '請選擇您的遊戲安裝方式',
    'settings.game_setup.existing': '我已有遊戲',
    'settings.game_setup.install': '安裝新遊戲',
    'settings.tab.profiles': '設定檔',
    'settings.tab.wine': 'Wine',
    'settings.tab.protonge': 'GE-Proton',
    'settings.tab.dalamud': 'Dalamud',
    'settings.tab.about': '關於',
    
    // General settings
    'settings.general.basic': '基本設定',
    'settings.general.profile_management': '設定檔管理',
    'settings.general.current_profile': '當前設定檔',
    'settings.general.add_profile': '新增',
    'settings.general.delete_profile': '刪除',
    'settings.general.profile_help': '切換設定檔會變更個別偏好與遊戲個人設定；全域設定不受影響。',
    'settings.global.basic': '全域設定',
    'settings.profile.add_title': '新增設定檔',
    'settings.profile.name_label': '設定檔名稱 (僅限英數字)',
    'settings.profile.desc_label': '設定檔說明',
    'settings.profile.desc_placeholder': '例如：日常遊玩、高難度副本',
    'settings.profile.current_desc': '當前設定檔說明',
    'settings.profile.edit_desc_title': '編輯設定檔說明',
    'settings.profile.edit_btn': '編輯說明',
    'settings.profile.copy_default': '複製預設設定檔的設定',
    'settings.profile.use': '應用',
    'settings.profile.select': '選取',
    'settings.profile.selected': '已選取',
    'settings.profile.active': '使用中',
    'settings.general.language': '語言',
    'settings.general.language_help': '選擇介面語言',
    'settings.general.test_mode': '測試模式',
    'settings.general.enable_pre_release': '接收測試通道更新',
    'settings.general.open_log': '開啟記錄資料夾',
    'settings.general.open_log_failed': '無法開啟記錄資料夾',
    'settings.general.game': '遊戲設定',
    'settings.general.game_path': '遊戲路徑',
    'settings.general.game_path_help': '指定遊戲安裝目錄',
    'settings.general.browse': '瀏覽',
    'settings.general.account': '帳號設定',
    'settings.general.remember_password': '記住密碼',
    'settings.general.remember_password_help': '儲存加密後的密碼',
    'settings.general.security': '安全設定',
    'settings.general.clear_otp': '清除 OTP 金鑰',
    'settings.general.clear_otp_help': '清除已儲存的雙重驗證金鑰，下次登入需重新輸入',
    'settings.general.clear_otp_confirm': '確定要清除帳號 {email} 的 OTP 金鑰嗎？',
    'settings.general.clear_otp_success': '已成功清除帳號 {email} 的 OTP 金鑰',
    'settings.general.clear_otp_not_found': '帳號 {email} 沒有儲存的 OTP 金鑰',
    'settings.general.clear_otp_no_account': '找不到帳號資訊',
    'settings.general.clear_otp_error': '清除 OTP 金鑰時發生錯誤',
    'settings.general.test_section': '測試功能',
    'settings.general.test_launch': '測試啟動遊戲',
    'settings.general.test_launch_help': '不需登入即可測試遊戲啟動，無法連線至伺服器',
    'settings.benchmark.title': '執行 Benchmark',
    'settings.benchmark.path': '測試程式執行目錄',
    'settings.benchmark.path_help': '資料夾內須包含 ffxiv-evercold-bench.exe。',
    'settings.benchmark.user_path': '測試資料保存目錄',
    'settings.benchmark.mode': '執行模式',
    'settings.benchmark.performance': '一般跑分',
    'settings.benchmark.character_creator': '角色建立',
    'settings.benchmark.display': '顯示模式',
    'settings.benchmark.display_hd': '視窗 1920 × 1080（HD）',
    'settings.benchmark.display_wqhd': '視窗 2560 × 1440（WQHD）',
    'settings.benchmark.display_borderless': '無邊框（桌面解析度）',
    'settings.benchmark.appearance': '角色外觀',
    'settings.benchmark.default_appearance': '預設外觀',
    'settings.benchmark.appearance_slot': '外觀存檔 {slot}',
    'settings.benchmark.costume': '服裝',
    'settings.benchmark.costume_number': '第 {number} 套服裝',
    'settings.benchmark.default_costume': '預設服裝',
    'settings.benchmark.recommended': '套用建議設定',
    'settings.benchmark.options_unavailable': '無法讀取角色外觀或服裝清單。',
    'settings.benchmark.run': '執行',
    'settings.benchmark.running': 'Benchmark 執行中…',
    'settings.benchmark.browse_failed': '無法開啟資料夾選擇器。',
    'settings.benchmark.exit_error': 'Benchmark 異常結束，結束代碼為 {code}。',
    'settings.general.test_launching': '啟動中...',
    'settings.general.test_success': '測試完成',
    'settings.general.test_failed': '測試失敗',
    'settings.general.abnormal_exit': '遊戲異常結束，Exit Code: {code}',
    'settings.general.theme': '主題設定',
    'settings.general.theme_help': '選擇介面主題配色',
    'settings.general.theme_dark': '深色',
    'settings.general.theme_light': '淺色',
    'settings.general.theme_valentine': '戀人節 💕',
    
    // Konami Code
    'settings.konami.description': '是否啟用 Dalamud 擴充套件框架？',
    'settings.konami.risk': '使用 Dalamud 可能導致帳號停權或遊戲閃退，相關風險請自行承擔。',
    'settings.konami.disable': '停用 Dalamud',
    'settings.konami.success': '✓ 設定已儲存',
    'settings.konami.error': '✗ 無法儲存設定',
    
    // Wine settings
    'settings.wine.environment': '環境設定',
    'settings.wine.runtime': 'Wine 版本',
    'settings.wine.runtime_architecture': '架構',
    'settings.wine.runtime_release': '版本',
    'settings.wine.runtime_description': '說明',
    'settings.wine.runtime_locked': '請在全域設定勾選測試模式，以切換 Wine 版本。',
    'settings.wine.runtime_help': '儲存或套用版本變更後，啟動器會下載所選版本並重建 Wine Prefix。遊戲執行中時，會等到遊戲關閉。',
    'settings.wine.runtime_stable': 'winecx 11.17',
    'settings.wine.runtime_stable_details': 'winecx 11.17 穩定版本，包含 DXMT。',
    'settings.wine.runtime_x86': 'winecx 12.0 RC1 (x86_64) · 實驗性',
    'settings.wine.runtime_x86_details': 'winecx 12.0 RC1，包含 DXMT。',
    'settings.wine.runtime_arm': 'winecx 12.0 RC1 (ARM64EC) · 實驗性',
    'settings.wine.runtime_arm_details': 'winecx 12.0 RC1，使用 ARM64EC + FEX，包含 DXMT。需要 macOS 27 或更新版本，無需使用 Game Mode Loader。',
    'settings.wine.graphics': '圖形設定',
    'settings.wine.metalfx': '啟用 MetalFX',
    'settings.wine.metalfx_help': 'Apple 升頻技術',
    'settings.wine.metalfx_factor': 'MetalFX 倍率',
    'settings.wine.metalfx_factor_help': '超解析倍率 (1x-4x，整數倍)',
    'settings.wine.hud': 'HUD 顯示',
    'settings.wine.hud_help': '顯示效能監控資訊',
    'settings.wine.hud_scale': 'HUD 大小',
    'settings.wine.native_resolution': '原生解析度',
    'settings.wine.native_resolution_help': '使用 Retina 原生解析度（畫質較高但效能需求較高）',
    'settings.wine.game_mode_loader': '啟用 Game Mode Loader',
    'settings.wine.game_mode_loader_help': '只有啟用 Loader 且遊戲進入 macOS 原生全螢幕時，Game Mode 才會啟用。設定於下次啟動遊戲時生效。',
    'settings.wine.game_mode_loader_arm_help': 'ARM64EC 版本已內建 Game Mode 支援。',
    'settings.wine.max_framerate': '最高幀率',
    'settings.wine.max_framerate_help': '限制最高 FPS (30-240)',
    'settings.discord_rpc.title': 'Discord Rich Presence',
    'settings.discord_rpc.description': '安裝 xbridge 以啟用遊戲內 Discord Rich Presence 橋接',
    'settings.discord_rpc.install_button': '安裝',
    'settings.discord_rpc.remove_button': '移除',
    'settings.discord_rpc.installing': '正在安裝 xbridge...',
    'settings.discord_rpc.install_success': 'xbridge 安裝成功',
    'settings.discord_rpc.install_failed': 'xbridge 安裝失敗',
    'settings.discord_rpc.removing': '正在移除 xbridge...',
    'settings.discord_rpc.remove_success': 'xbridge 已移除',
    'settings.discord_rpc.remove_failed': 'xbridge 移除失敗',
    'settings.discord_rpc.status_unknown': '尚未檢查',
    'settings.discord_rpc.status_installed': '已安裝',
    'settings.discord_rpc.status_not_installed': '未安裝',
    'settings.discord_rpc.status_error': '檢查失敗',
    'settings.wine.advanced': '進階設定',
    'settings.wine.fsync': 'Fsync',
    'settings.wine.fsync_help': '快速同步機制 (Linux)',
    'settings.wine.msync': 'Msync',
    'settings.wine.msync_help': 'macOS 同步機制',
    'settings.wine.use_home_alias': '啟用Home目錄相容模式',
    'settings.wine.use_home_alias_help': '在 /tmp 建立 Home 目錄別名，改善特殊使用者目錄名稱的路徑相容性',
    'settings.wine.wine_debug': 'Wine Debug 參數',
    'settings.wine.wine_debug_help': 'Wine 除錯參數 (例如: -all,+module，留空停用)',
    'settings.wine.keyboard_mapping': '按鍵映射',

    'settings.wine.key_mapping_section': '按鍵設定',
    'settings.wine.left_option': '左側 Option 鍵',
    'settings.wine.right_option': '右側 Option 鍵',
    'settings.wine.left_command': '左側 Command 鍵',
    'settings.wine.right_command': '右側 Command 鍵',
    'settings.wine.key_as_alt': '映射為 Alt',
    'settings.wine.key_as_option': '保持 Option',
    'settings.wine.key_as_ctrl': '映射為 Ctrl',
    'settings.wine.key_as_alt_key': '映射為 Alt',
    'settings.wine.tools': 'Wine 工具',
    'settings.wine.open_winecfg': '開啟 Winecfg',
    'settings.wine.open_regedit': '開啟登錄編輯器',
    'settings.wine.open_cmd': '開啟命令列',
    'settings.wine.tool_failed': '無法開啟 {tool}',
    'settings.wine.launching_tool': '正在啟動 Wine 工具...',
    
    // Wine-XIV settings (Linux)
    'settings.protonge.graphics': '圖形設定',
    'settings.protonge.dxvk_hud': 'DXVK HUD 顯示',
    'settings.protonge.dxvk_hud_help': '顯示 DXVK 效能監控資訊',
    'settings.protonge.max_framerate': '最高幀率',
    'settings.protonge.max_framerate_help': '限制最高 FPS (30-240)',
    'settings.protonge.performance': '效能設定',
    'settings.protonge.gamemode': '啟用 GameMode',
    'settings.protonge.gamemode_help': 'Feral GameMode 效能優化',
    'settings.protonge.advanced': '進階設定',
    'settings.protonge.esync': 'Esync',
    'settings.protonge.esync_help': '事件同步機制，提升多執行緒效能',
    'settings.protonge.fsync': 'Fsync',
    'settings.protonge.fsync_help': '快速同步機制（需要 Linux 核心 5.16+）',
    'settings.protonge.alsa_spacial': 'ALSA 空間音效向下混音',
    'settings.protonge.alsa_spacial_help': '優化耳機雙聲道環繞聽感，改善音訊相容性',
    'settings.protonge.alsa_channels': 'ALSA 聲道數',
    'settings.protonge.alsa_channels_help': '強制指定聲道數（如 2 聲道，6 代表 5.1 聲道）',
    'settings.protonge.use_proton_optiscaler': '啟用 OptiScaler',
    'settings.protonge.use_proton_optiscaler_help': 'GE-Proton 整合的第三方升頻與補幀工具。進入遊戲後，按 Insert 開啟 OptiScaler 設定面板。',
    'settings.protonge.use_proton_discord_bridge': '使用 Proton 內建 Discord 橋接',
    'settings.protonge.use_proton_discord_bridge_help': '啟用 GE-Proton 11 原生 Discord 狀態橋接器',
    'settings.protonge.wine_debug': 'Wine Debug',
    'settings.protonge.wine_debug_help': 'Wine 除錯旗標（進階使用者，例如：-all,+module）',
    'settings.protonge.extra_env_vars': '額外環境變數',
    'settings.protonge.extra_env_vars_help': '每行一個 KEY=VALUE，將覆蓋預設 Wine 環境變數',
    'settings.protonge.launch_options': '啟動選項(實驗性功能)',
    'settings.protonge.launch_options_help': '使用 %command% 代表遊戲指令，例如：~/fgmod/fgmod %command%',
    
    // Dalamud settings
    'settings.dalamud.basic': '基本設定',
    'settings.dalamud.enable': '啟用 Dalamud',
    'settings.dalamud.enable_help': '載入遊戲插件框架',
    'settings.dalamud.version': 'Dalamud 版本',
    'settings.dalamud.upstream_version': '國際服上游版本',
    'settings.dalamud.tc_version': 'TC 修補版本',
    'settings.dalamud.prerelease_version': 'Pre-release 版次',
    'settings.dalamud.not_installed': '未安裝',
    'settings.dalamud.not_available': '—',
    'settings.dalamud.none': '無',
    'settings.dalamud.version_unknown': '未知',
    'settings.dalamud.version_load_failed': '讀取失敗',
    'settings.dalamud.path': 'Dalamud 路徑',
    'settings.dalamud.path_help': '固定於 Application Support 目錄',
    'settings.dalamud.injection': '注入設定',
    'settings.dalamud.inject_delay': '注入延遲',
    'settings.dalamud.inject_delay_help': '遊戲啟動後等待時間（毫秒）',
    'settings.dalamud.entrypoint_mode': 'EntryPoint 模式',
    'settings.dalamud.entrypoint_mode_help': '由注入器直接啟動遊戲，無需等待延遲',
    'settings.dalamud.use_prerelease': '使用最新 Pre-release 版本',
    'settings.dalamud.use_prerelease_help': '從 GitHub Releases 自動取得最新 pre-release 版本，無 pre-release 時 fallback 至最新 stable',
    'settings.dalamud.advanced_settings': '進階設定',
    'settings.dalamud.safe_mode': '安全模式',
    'settings.dalamud.safe_mode_help': '停用所有第三方插件',
    'settings.dalamud.plugin_repo': '插件倉庫 URL',
    'settings.dalamud.plugin_repo_help': '自訂插件來源',
    'settings.dalamud.test_section': '測試功能',
    'settings.dalamud.test_launch': '測試啟動遊戲',
    'settings.dalamud.test_launch_help': '不需登入即可測試遊戲啟動，無法連線至伺服器',
    'settings.dalamud.test_launching': '啟動中...',
    'settings.dalamud.test_success': '測試完成',
    'settings.dalamud.test_failed': '啟動失敗',
    'settings.dalamud.game_running': '遊戲執行中...',
    'settings.dalamud.game_exited': '遊戲已結束',
    'settings.dalamud.abnormal_exit': '遊戲異常結束，Exit Code: {{code}}',
    
    // Settings general
    'settings.applied': '設定已套用',
    
    // About page
    'settings.about.app_info': '應用程式資訊',
    'settings.about.version': '版本',
    'settings.about.tech_info': '技術資訊',
    'settings.about.electron': 'Electron',
    'settings.about.wine': 'Wine',
    'settings.about.platform': '平台',
    'settings.about.links': '連結',
    'settings.about.github': 'GitHub 儲存庫',
    'settings.about.license': '授權條款',
    'settings.about.third_party': '第三方授權',
    'settings.about.show_license': '顯示授權條款',
    'settings.about.show_third_party': '顯示第三方授權',
    
    // Messages
    'message.welcome': '歡迎來到艾歐澤亞',
    'message.error': '發生錯誤',
    'message.success': '操作成功',
    
    // Login page
    'login.email': '帳號 (Email)',
    'login.password': '密碼',
    'login.otp': 'OTP 驗證碼',
    'login.otp.placeholder': '000000',
    'login.otpSecret': 'OTP 金鑰 (Base32)',
    'login.otpSecret.help': '請輸入您的 OTP 金鑰以啟用自動填入功能',
    'login.button': '登入遊戲',
    'login.loading': '登入中...',
    'login.success': '登入成功！',
    'login.autoFillOTP': '自動填入 OTP',
    'login.rememberPassword': '記住帳號密碼',
    'login.system_error': '系統錯誤：無法連接到後端。請重新啟動應用程式。',
    'login.invalid_email': '電子郵件格式錯誤',
    'login.password_too_short': '密碼長度不足',
    'login.invalid_otp': 'OTP 必須為 6 位數字',
    'login.no_session': '沒有有效的登入 Session',
    'login.env_not_ready': '環境尚未就緒，請等待初始化完成',
    'login.launching': '啟動中...',
    'login.wine_launched': 'Wine 配置已啟動',
    'login.launch_failed': '啟動失敗: {message}',
    'login.launch_error': '啟動遊戲時發生錯誤',
    'login.wine_config_failed': '無法啟動 Wine 配置',
    'login.game_launched': '遊戲已啟動',
    'login.game_running': '遊戲執行中',
    'login.game_exit_abnormal': '遊戲異常結束 (Exit Code: {exitCode})',
    'login.game_exit_warning_title': '遊戲異常結束',
    'login.preparing': '準備中...',
    'login.checking_updates': '檢查遊戲更新...',
    'login.downloading_patches': '更新檔下載中',
    'login.download_progress': '{downloaded}/{total} MB',
    'login.download_speed': '{speed} MB/s',
    'login.time_remaining': '剩餘時間: {time}',
    'login.update_complete': '更新完成',
    'login.updating': '更新',
    'login.game_updating': '遊戲更新中',
    'login.patch_progress': '更新檔',
    'login.threads': '線程',
    'login.remaining': '剩餘',
    'login.downloading_short': '下載',
    'login.installing_short': '安裝',
    'login.remaining_short': '剩',
    'login.installing_patches': '安裝更新檔中',
    'login.cleaning_up': '清理暫存檔案中',
    
    // Dalamud update
    'login.dalamud_checking': '檢查 Dalamud 更新...',
    'login.dalamud_downloading': '下載 Dalamud...',
    'login.dalamud_extracting': '解壓縮 Dalamud...',
    'login.dalamud_runtime': '下載 .NET Runtime...',
    'login.dalamud_assets': '下載 Dalamud 資源...',
    'login.dalamud_verifying': '驗證資源檔案...',
    'login.dalamud_complete': 'Dalamud 更新完成',
    'login.dalamud_failed': 'Dalamud 更新失敗',
    
    'login.sub_crystal': '水晶訂閱',
    'login.sub_credit': '信用卡訂閱',
    'login.sub_free': '免費試玩',
    'login.sub_unknown': '未知',
    'login.game_setup.title': '遊戲目錄設定',
    'login.game_setup.description': '首次使用需要設定遊戲目錄，請選擇您的情況',
    'login.game_setup.existing': '我已有遊戲',
    'login.game_setup.install': '安裝新遊戲',
    'login.game_setup.select_existing': '選擇現有遊戲目錄',
    'login.game_setup.select_install': '選擇遊戲安裝位置',
    'login.game_setup.error_select': '無法選擇目錄',
    'login.game_setup.error_invalid': '無效的遊戲目錄：{reason}',
    'login.game_setup.error_create': '無法創建遊戲目錄',
    'login.game_setup.error_general': '設定遊戲目錄時發生錯誤',
    'login.game_setup.validation.not_exist': '目錄不存在',
    'login.game_setup.validation.missing_subdirs': '缺少必要的子目錄 (game, boot)',
    'login.time_less_1h': '不足 1 小時',
    'login.days': '天',
    'login.hours': '小時',
    'login.minutes': '分',
    'login.seconds': '秒',
    'login.sub_type': '訂閱方式：',
    'login.remain_time': '剩餘時間：',
    'login.remain_unlimited': '無限制',
    'login.session_time': 'Session 已建立：',
    'login.session_expired_warning': '⚠️ Session 已超過 3 小時，請重新登入以避免無法啟動遊戲',
    'login.init_env': '正在初始化環境...',
    'login.init_complete': '✓ 環境初始化完成',
    'login.init_failed': '初始化失敗: {message}',
    'login.env_init_failed': '環境初始化失敗',
    'login.backend_disconnected': '後端連線中斷，請檢查後端服務狀態',
    'login.backend_failed': '後端連線失敗',
    'login.connection_failed': '無法建立連線',
    
    // Progress messages
    'progress.checking': '正在檢查 Wine Prefix...',
    'progress.creating_prefix': '正在建立 Wine Prefix...',
    'progress.installing_fonts': '正在安裝字型...',
    'progress.downloading_fonts': '正在下載 Wine 字型...',
    'progress.warming_up_gstreamer': '正在預熱 GStreamer...',
    'progress.setting_locale': '正在設定語系...',
    'progress.configuring_media': '正在配置 MediaFoundation...',
    'progress.complete': '初始化完成',
    'progress.already_initialized': 'Wine 已初始化',
    'progress.skip_windows': '無需初始化',
    
    // Error messages
    'error.auth_failed': '帳號或密碼錯誤',
    'error.invalid_otp': 'OTP 驗證碼錯誤',
    'error.captcha_failed': '人機驗證失敗，請重試',
    'error.network_error': '網路連線錯誤',
    'error.invalid_request': '請求格式錯誤',
    'error.server_unavailable': '無法連線到伺服器，請檢查網路連線',
    'error.unknown': '發生未知錯誤',
    'error.init_failed': '初始化失敗：{message}',
    'error.init_exception': '初始化異常：{message}',
    
    // API Error codes - Authentication
    'error.auth_invalid_credentials': '帳號或密碼錯誤',
    'error.auth_invalid_otp': 'OTP 格式錯誤',
    'error.auth_session_expired': '登入階段已過期，請重新登入',
    
    // API Error codes - Game
    'error.game_path_not_configured': '尚未設定遊戲路徑',
    'error.game_path_invalid': '遊戲路徑無效',
    'error.game_launch_failed': '遊戲啟動失敗',
    'error.game_already_running': '遊戲已在執行中',
    
    // API Error codes - Update
    'error.update_check_failed': '檢查更新失敗',
    'error.update_download_failed': '下載更新失敗',
    'error.update_install_failed': '安裝更新失敗',
    
    // API Error codes - Config
    'error.config_load_failed': '載入設定失敗',
    'error.config_save_failed': '儲存設定失敗',
    'error.config_invalid': '設定格式錯誤',
    
    // API Error codes - Wine
    'error.wine_init_failed': 'Wine 初始化失敗',
    'error.wine_config_failed': 'Wine 設定失敗',
    'error.wine_tool_launch_failed': '無法啟動 Wine 工具',
    
    // API Error codes - Dalamud
    'error.dalamud_update_failed': 'Dalamud 更新失敗',
    'error.dalamud_install_failed': 'Dalamud 安裝失敗',
    'error.dalamud_inject_failed': 'Dalamud 注入失敗',
    
    // API Error codes - Environment
    'error.env_init_failed': '環境初始化失敗',
    'error.download_failed': 'Wine 下載失敗',
    'error.initialization_failed': '環境初始化失敗',
    
    // API Error codes - System
    'error.internal_error': '系統內部錯誤',
    'error.validation_failed': '資料驗證失敗',
    'error.service_unavailable': '服務暫時無法使用',
    
    // App auto-update
    'app_update.checking': '檢查應用程式更新...',
    'app_update.available_msg': '新版本 {{version}} 已發布',
    'app_update.download': '下載更新',
    'app_update.later': '稍後提醒',
    'app_update.starting': '準備下載...',
    'app_update.downloading': '下載更新中',
    'app_update.ready_msg': '版本 {{version}} 已下載完成',
    'app_update.restart': '立即重啟更新',
    'app_update.restart_later': '下次啟動時安裝',
    'app_update.reminder_available': '🔔 發現新版本',
    'app_update.reminder_ready': '✅ 更新已就緒，點此重啟',
    'app_update.whats_new': '📋 更新內容',
    'rosetta.title': '需要安裝 Rosetta 2',
    'rosetta.description': '目前的 Wine 需要 Rosetta 2 才能執行。安裝過程可能需要幾分鐘，完成後 Launcher 會自動重新啟動。',
    'rosetta.terms_prefix': '按下「安裝 Rosetta 並重新啟動」即表示您同意 Apple 的',
    'rosetta.terms_link': '軟體授權條款',
    'rosetta.terms_suffix': '。',
    'rosetta.install_restart': '安裝 Rosetta 並重新啟動',
    'rosetta.installing': '正在安裝 Rosetta…',
    'rosetta.restarting': '正在重新啟動 Launcher…',
    'rosetta.restart': '重新啟動 Launcher',
    'rosetta.install_failed': '無法安裝 Rosetta，請確認網路連線後重試。',
    'rosetta.invalid_request': '安裝請求無效，請重新啟動 Launcher 後再試。',
    'rosetta.install_in_progress': 'Rosetta 正在安裝中，請稍候。',
    'rosetta.not_ready': '請先完成 Rosetta 安裝，再重新啟動 Launcher。',
    'rosetta.restart_in_progress': 'Launcher 正在重新啟動，請稍候。',
    'rosetta.restart_failed': 'Rosetta 已安裝，但無法自動重新啟動。請完全結束並重新啟動 Launcher。'
  },
  
  'en-US': {
    // Application
    'app.title': 'XIVTheCalamity',
    'app.subtitle': 'Final Fantasy XIV Cross-Platform Launcher',
    
    // Buttons
    'button.launch': '🎮 Launch Game',
    'button.settings': 'Settings',
    'button.cancel': 'Cancel',
    'button.confirm': 'Confirm',
    'button.save': 'Save',
    'button.apply': 'Apply',
    'button.ok': 'OK',
    'dialog.notice': 'Notice',
    'dialog.warning': 'Warning',
    'dialog.error': 'Error',
    'button.close': 'Close',
    'button.minimize': 'Minimize',
    'button.maximize': 'Maximize',
    'button.select': 'Select',
    'button.create': 'Create',
    'button.yes': 'Yes',
    'button.no': 'No',
    'button.relogin': '🔄 Re-login',
    'button.delete': 'Delete',
    
    // Account
    'account.login': 'Login',
    'account.logout': 'Logout',
    'account.username': 'Username',
    'account.password': 'Password',
    'account.otp': 'One-Time Password',
    'account.remember': 'Remember Account',
    'account.management': 'Account Management',
    'account.no_saved': 'No saved accounts',
    'account.delete_confirm': 'Are you sure you want to delete account {email}?',
    
    // Game
    'game.launching': 'Launching game...',
    'game.running': 'Game is running',
    'game.stopped': 'Game stopped',
    
    // Progress (Environment Initialization)
    'progress.checking_wine': 'Checking Wine status',
    'progress.checking_rosetta': 'Checking Rosetta status',
    'progress.downloading_wine': 'Downloading Wine',
    'progress.extracting_wine': 'Extracting Wine',
    'progress.installing_wine': 'Installing Wine',
    'progress.extracting': 'Extracting',
    'progress.wine_ready': 'Wine is ready',
    'progress.wine_downloaded': 'Wine download complete',
    'progress.initializing_prefix': 'Initializing Wine Prefix',
    'progress.init_wine_prefix': 'Initializing Wine Prefix',
    'progress.prefix_initialized': 'Wine Prefix is ready',
    'progress.installing_dlls': 'Installing DXVK libraries',
    'progress.checking_dxvk': 'Checking DXVK',
    'progress.environment_ready': 'Environment is ready',
    'progress.detecting_distro': 'Detecting operating system',
    
    // Update & Patch Progress
    'progress.checking_updates': 'Checking for game updates',
    'progress.up_to_date': 'Game is up to date',
    'progress.downloading_patches': 'Downloading patches',
    'progress.download_started': 'Download started',
    'progress.downloading': 'Downloading',
    'progress.download_complete': 'Download complete',
    'progress.installing': 'Installing',
    'progress.installing_graphics': 'Installing graphics drivers',
    'progress.all_complete': 'All complete',
    'progress.download_error': 'Download error',
    'progress.install_error': 'Installation error',
    'progress.check_failed': 'Check failed',
    
    // Error Messages
    'error.wine_download_failed': 'Wine download failed',
    'error.wine_arm64ec_unsupported': 'Wine ARM64EC requires a Mac with Apple silicon running macOS 27 or later.',
    'error.rosetta_required': 'The current Wine runtime requires Rosetta 2, but Rosetta is not installed on this Mac.\n\nOpen Terminal, run the following command, and follow the installation instructions:\nsoftwareupdate --install-rosetta\n\nAfter installation, fully quit and restart XIVTheCalamity.',
    'error.dxvk_download_failed': 'DXVK download failed',
    
    // Update
    'update.checking': 'Checking for updates...',
    'update.available': 'Update available',
    'update.downloading': 'Downloading...',
    'update.installing': 'Installing...',
    'update.completed': 'Update completed',
    
    // Settings
    'settings.title': 'Settings',
    'settings.save_success': 'Settings saved',
    'settings.save_failed': 'Failed to save',
    'settings.load_failed': 'Failed to load settings',
    'settings.applying': 'Applying settings...',
    'settings.apply_wine_failed': 'Failed to apply Wine settings',
    
    // Settings tabs
    'settings.tab.global': 'Global',
    'settings.tab.general': 'General',
    'settings.game_setup.title': 'Game Directory Setup',
    'settings.game_setup.description': 'Choose how to set up your game installation',
    'settings.game_setup.existing': 'Use Existing Installation',
    'settings.game_setup.install': 'Install New Game',
    'settings.tab.profiles': 'Profiles',
    'settings.tab.wine': 'Wine',
    'settings.tab.protonge': 'GE-Proton',
    'settings.tab.dalamud': 'Dalamud',
    'settings.tab.about': 'About',
    
    // General settings
    'settings.general.basic': 'Basic Settings',
    'settings.general.profile_management': 'Profile Management',
    'settings.general.current_profile': 'Current Profile',
    'settings.general.add_profile': 'Add',
    'settings.general.delete_profile': 'Delete',
    'settings.general.profile_help': 'Switching profiles changes individual preferences and game configuration. Global settings are unchanged.',
    'settings.global.basic': 'Global Settings',
    'settings.profile.add_title': 'Add Profile',
    'settings.profile.name_label': 'Profile Name (letters/numbers only)',
    'settings.profile.desc_label': 'Profile Description',
    'settings.profile.desc_placeholder': 'e.g. Daily play, Savage raids',
    'settings.profile.current_desc': 'Current Profile Description',
    'settings.profile.edit_desc_title': 'Edit Profile Description',
    'settings.profile.edit_btn': 'Edit Description',
    'settings.profile.copy_default': 'Copy settings from default profile',
    'settings.profile.use': 'Apply',
    'settings.profile.select': 'Select',
    'settings.profile.selected': 'Selected',
    'settings.profile.active': 'Active',
    'settings.general.language': 'Language',
    'settings.general.language_help': 'Select interface language',
    'settings.general.test_mode': 'Test Mode',
    'settings.general.enable_pre_release': 'Receive Pre-Release Updates',
    'settings.general.open_log': 'Open Log Folder',
    'settings.general.open_log_failed': 'Failed to open log folder',
    'settings.general.game': 'Game Settings',
    'settings.general.game_path': 'Game Path',
    'settings.general.game_path_help': 'Specify game installation directory',
    'settings.general.browse': 'Browse',
    'settings.general.account': 'Account Settings',
    'settings.general.remember_password': 'Remember Password',
    'settings.general.remember_password_help': 'Store encrypted password',
    'settings.general.security': 'Security Settings',
    'settings.general.clear_otp': 'Clear OTP Key',
    'settings.general.clear_otp_help': 'Remove saved two-factor authentication key, requires re-entry on next login',
    'settings.general.clear_otp_confirm': 'Are you sure you want to clear the OTP key for account {email}?',
    'settings.general.clear_otp_success': 'Successfully cleared OTP key for account {email}',
    'settings.general.clear_otp_not_found': 'No OTP key found for account {email}',
    'settings.general.clear_otp_no_account': 'No account information found',
    'settings.general.clear_otp_error': 'An error occurred while clearing OTP key',
    'settings.general.test_section': 'Test Features',
    'settings.general.test_launch': 'Test Launch Game',
    'settings.general.test_launch_help': 'Test game launch without login, cannot connect to server',
    'settings.benchmark.title': 'Run Benchmark',
    'settings.benchmark.path': 'Benchmark Program Directory',
    'settings.benchmark.path_help': 'This folder must contain ffxiv-evercold-bench.exe.',
    'settings.benchmark.user_path': 'Test Data Directory',
    'settings.benchmark.mode': 'Run Mode',
    'settings.benchmark.performance': 'Performance Benchmark',
    'settings.benchmark.character_creator': 'Character Creator',
    'settings.benchmark.display': 'Display Mode',
    'settings.benchmark.display_hd': 'Windowed 1920 × 1080 (HD)',
    'settings.benchmark.display_wqhd': 'Windowed 2560 × 1440 (WQHD)',
    'settings.benchmark.display_borderless': 'Borderless (Desktop Resolution)',
    'settings.benchmark.appearance': 'Character Appearance',
    'settings.benchmark.default_appearance': 'Default Appearance',
    'settings.benchmark.appearance_slot': 'Appearance Slot {slot}',
    'settings.benchmark.costume': 'Costume',
    'settings.benchmark.costume_number': 'Costume {number}',
    'settings.benchmark.default_costume': 'Default Costume',
    'settings.benchmark.recommended': 'Apply Recommended Settings',
    'settings.benchmark.options_unavailable': 'Could not load character appearances or costumes.',
    'settings.benchmark.run': 'Run',
    'settings.benchmark.running': 'Benchmark Running…',
    'settings.benchmark.browse_failed': 'Could not open the folder picker.',
    'settings.benchmark.exit_error': 'Benchmark exited with code {code}.',
    'settings.general.test_launching': 'Launching...',
    'settings.general.test_success': 'Test Complete',
    'settings.general.test_failed': 'Test Failed',
    'settings.general.abnormal_exit': 'Game exited abnormally, Exit Code: {code}',
    'settings.general.theme': 'Theme',
    'settings.general.theme_help': 'Select interface color theme',
    'settings.general.theme_dark': 'Dark',
    'settings.general.theme_light': 'Light',
    'settings.general.theme_valentine': "Valentine's Day 💕",
    
    // Konami Code
    'settings.konami.description': 'Enable the Dalamud plugin framework?',
    'settings.konami.risk': 'Dalamud may lead to account suspension or game crashes. Use at your own risk.',
    'settings.konami.disable': 'Disable Dalamud',
    'settings.konami.success': '✓ Setting saved',
    'settings.konami.error': '✗ Unable to save setting',
    
    // Wine settings
    'settings.wine.environment': 'Environment',
    'settings.wine.runtime': 'Wine version',
    'settings.wine.runtime_architecture': 'Architecture',
    'settings.wine.runtime_release': 'Version',
    'settings.wine.runtime_description': 'Description',
    'settings.wine.runtime_locked': 'Enable Test Mode in Global Settings to switch Wine versions.',
    'settings.wine.runtime_help': 'Saving or applying a version change downloads the selected version and rebuilds the Wine prefix. If the game is running, the switch waits for it to close.',
    'settings.wine.runtime_stable': 'winecx 11.17',
    'settings.wine.runtime_stable_details': 'Stable winecx 11.17 with DXMT.',
    'settings.wine.runtime_x86': 'winecx 12.0 RC1 (x86_64) · Experimental',
    'settings.wine.runtime_x86_details': 'winecx 12.0 RC1 with DXMT.',
    'settings.wine.runtime_arm': 'winecx 12.0 RC1 (ARM64EC) · Experimental',
    'settings.wine.runtime_arm_details': 'winecx 12.0 RC1 with ARM64EC + FEX and DXMT. Requires macOS 27 or later and works without Game Mode Loader.',
    'settings.wine.graphics': 'Graphics',
    'settings.wine.metalfx': 'Enable MetalFX',
    'settings.wine.metalfx_help': 'Apple upscaling technology',
    'settings.wine.metalfx_factor': 'MetalFX Factor',
    'settings.wine.metalfx_factor_help': 'Upscaling factor (1x-4x, integer multiples)',
    'settings.wine.hud': 'HUD Display',
    'settings.wine.hud_help': 'Show performance monitoring overlay',
    'settings.wine.hud_scale': 'HUD Scale',
    'settings.wine.native_resolution': 'Native Resolution',
    'settings.wine.native_resolution_help': 'Use Retina native resolution (higher quality but more demanding)',
    'settings.wine.game_mode_loader': 'Enable Game Mode Loader',
    'settings.wine.game_mode_loader_help': 'Game Mode only activates when the loader is enabled and the game enters native macOS full screen. This setting takes effect the next time you launch the game.',
    'settings.wine.game_mode_loader_arm_help': 'The ARM64EC build includes Game Mode support.',
    'settings.wine.max_framerate': 'Max Framerate',
    'settings.wine.max_framerate_help': 'Limit maximum FPS (30-240)',
    'settings.discord_rpc.title': 'Discord Rich Presence',
    'settings.discord_rpc.description': 'Install xbridge to enable in-game Discord Rich Presence bridging',
    'settings.discord_rpc.install_button': 'Install',
    'settings.discord_rpc.remove_button': 'Remove',
    'settings.discord_rpc.installing': 'Installing xbridge...',
    'settings.discord_rpc.install_success': 'xbridge installed successfully',
    'settings.discord_rpc.install_failed': 'Failed to install xbridge',
    'settings.discord_rpc.removing': 'Removing xbridge...',
    'settings.discord_rpc.remove_success': 'xbridge removed successfully',
    'settings.discord_rpc.remove_failed': 'Failed to remove xbridge',
    'settings.discord_rpc.status_unknown': 'Not checked',
    'settings.discord_rpc.status_installed': 'Installed',
    'settings.discord_rpc.status_not_installed': 'Not installed',
    'settings.discord_rpc.status_error': 'Check failed',
    'settings.wine.advanced': 'Advanced',
    'settings.wine.fsync': 'Fsync',
    'settings.wine.fsync_help': 'Fast synchronization (Linux)',
    'settings.wine.msync': 'Msync',
    'settings.wine.msync_help': 'macOS synchronization',
    'settings.wine.use_home_alias': 'Enable Home directory compatibility mode',
    'settings.wine.use_home_alias_help': 'Create a Home alias under /tmp to improve path compatibility with special user directory names',
    'settings.wine.wine_debug': 'Wine Debug Parameters',
    'settings.wine.wine_debug_help': 'Wine debug parameters (e.g., -all,+module, leave empty to disable)',
    'settings.wine.keyboard_mapping': 'Keyboard & Input',

    'settings.wine.key_mapping_section': 'Key Mapping',
    'settings.wine.left_option': 'Left Option Key',
    'settings.wine.right_option': 'Right Option Key',
    'settings.wine.left_command': 'Left Command Key',
    'settings.wine.right_command': 'Right Command Key',
    'settings.wine.key_as_alt': 'Map as Alt',
    'settings.wine.key_as_option': 'Keep as Option',
    'settings.wine.key_as_ctrl': 'Map as Ctrl',
    'settings.wine.key_as_alt_key': 'Map as Alt',
    'settings.wine.tools': 'Wine Tools',
    'settings.wine.open_winecfg': 'Open Winecfg',
    'settings.wine.open_regedit': 'Open Registry Editor',
    'settings.wine.open_cmd': 'Open Command Prompt',
    'settings.wine.tool_failed': 'Failed to open {tool}',
    'settings.wine.launching_tool': 'Launching Wine tool...',
    
    // Wine-XIV settings (Linux)
    'settings.protonge.graphics': 'Graphics Settings',
    'settings.protonge.dxvk_hud': 'DXVK HUD Display',
    'settings.protonge.dxvk_hud_help': 'Show DXVK performance overlay',
    'settings.protonge.max_framerate': 'Maximum Framerate',
    'settings.protonge.max_framerate_help': 'Limit maximum FPS (30-240)',
    'settings.protonge.performance': 'Performance Settings',
    'settings.protonge.gamemode': 'Enable GameMode',
    'settings.protonge.gamemode_help': 'Feral GameMode optimization',
    'settings.protonge.advanced': 'Advanced Settings',
    'settings.protonge.esync': 'Esync',
    'settings.protonge.esync_help': 'Event synchronization for better multi-threading',
    'settings.protonge.fsync': 'Fsync',
    'settings.protonge.fsync_help': 'Fast synchronization (requires Linux kernel 5.16+)',
    'settings.protonge.alsa_spacial': 'ALSA Spatial Audio Downmix',
    'settings.protonge.alsa_spacial_help': 'Optimize spatial downmixing, improving audio compatibility',
    'settings.protonge.alsa_channels': 'ALSA Audio Channels',
    'settings.protonge.alsa_channels_help': 'Force specified audio channels (e.g. 2 for stereo, 6 for 5.1)',
    'settings.protonge.use_proton_optiscaler': 'Enable OptiScaler',
    'settings.protonge.use_proton_optiscaler_help': 'A third-party upscaling and frame generation tool integrated into GE-Proton. Press Insert in-game to open the OptiScaler settings panel.',
    'settings.protonge.use_proton_discord_bridge': 'Use Proton Built-in Discord Bridge',
    'settings.protonge.use_proton_discord_bridge_help': 'Enable GE-Proton 11 native Discord Rich Presence bridge',
    'settings.protonge.wine_debug': 'Wine Debug',
    'settings.protonge.wine_debug_help': 'Wine debug flags (advanced users, e.g., -all,+module)',
    'settings.protonge.extra_env_vars': 'Extra Environment Variables',
    'settings.protonge.extra_env_vars_help': 'One KEY=VALUE per line, overrides default Wine environment variables',
    'settings.protonge.launch_options': 'Launch Options (Experimental)',
    'settings.protonge.launch_options_help': 'Use %command% as a placeholder for the game command, e.g.: ~/fgmod/fgmod %command%',
    
    // Dalamud settings
    'settings.dalamud.basic': 'Basic Settings',
    'settings.dalamud.enable': 'Enable Dalamud',
    'settings.dalamud.enable_help': 'Load game plugin framework',
    'settings.dalamud.version': 'Dalamud Version',
    'settings.dalamud.upstream_version': 'Global Upstream Version',
    'settings.dalamud.tc_version': 'TC Patch Revision',
    'settings.dalamud.prerelease_version': 'Pre-release Revision',
    'settings.dalamud.not_installed': 'Not installed',
    'settings.dalamud.not_available': '—',
    'settings.dalamud.none': 'None',
    'settings.dalamud.version_unknown': 'Unknown',
    'settings.dalamud.version_load_failed': 'Failed to load',
    'settings.dalamud.path': 'Dalamud Path',
    'settings.dalamud.path_help': 'Fixed in Application Support directory',
    'settings.dalamud.injection': 'Injection Settings',
    'settings.dalamud.inject_delay': 'Inject Delay',
    'settings.dalamud.inject_delay_help': 'Wait time after game starts (milliseconds)',
    'settings.dalamud.entrypoint_mode': 'EntryPoint Mode',
    'settings.dalamud.entrypoint_mode_help': 'Dalamud.Injector starts the game directly, no delay needed',
    'settings.dalamud.use_prerelease': 'Use Latest Pre-release Version',
    'settings.dalamud.use_prerelease_help': 'Automatically fetch the latest pre-release from GitHub Releases; falls back to the latest stable release if none is available',
    'settings.dalamud.advanced_settings': 'Advanced Settings',
    'settings.dalamud.safe_mode': 'Safe Mode',
    'settings.dalamud.safe_mode_help': 'Disable all third-party plugins',
    'settings.dalamud.plugin_repo': 'Plugin Repository URL',
    'settings.dalamud.plugin_repo_help': 'Custom plugin source',
    'settings.dalamud.test_section': 'Test Features',
    'settings.dalamud.test_launch': 'Test Launch Game',
    'settings.dalamud.test_launch_help': 'Test game launch without login, cannot connect to server',
    'settings.dalamud.test_launching': 'Launching...',
    'settings.dalamud.test_success': 'Test Complete',
    'settings.dalamud.test_failed': 'Launch Failed',
    'settings.dalamud.game_running': 'Game Running...',
    'settings.dalamud.game_exited': 'Game Exited',
    'settings.dalamud.abnormal_exit': 'Game exited abnormally, Exit Code: {{code}}',
    
    // Settings general
    'settings.applied': 'Settings applied',
    
    // About page
    'settings.about.app_info': 'Application Information',
    'settings.about.version': 'Version',
    'settings.about.tech_info': 'Technical Information',
    'settings.about.electron': 'Electron',
    'settings.about.wine': 'Wine',
    'settings.about.platform': 'Platform',
    'settings.about.links': 'Links',
    'settings.about.github': 'GitHub Repository',
    'settings.about.license': 'License',
    'settings.about.third_party': 'Third Party Licenses',
    'settings.about.show_license': 'Show License',
    'settings.about.show_third_party': 'Show Third Party Licenses',
    
    // Messages
    'message.welcome': 'Welcome to Eorzea',
    'message.error': 'Error occurred',
    'message.success': 'Operation successful',
    
    // Login page
    'login.email': 'Account (Email)',
    'login.password': 'Password',
    'login.otp': 'OTP Code',
    'login.otp.placeholder': '000000',
    'login.otpSecret': 'OTP Secret (Base32)',
    'login.otpSecret.help': 'Enter your OTP secret key to enable auto-fill',
    'login.button': 'Login to Game',
    'login.loading': 'Logging in...',
    'login.success': 'Login Successful!',
    'login.autoFillOTP': 'Auto-fill OTP',
    'login.rememberPassword': 'Remember Account & Password',
    'login.system_error': 'System error: Cannot connect to backend. Please restart the application.',
    'login.invalid_email': 'Invalid email format',
    'login.password_too_short': 'Password too short',
    'login.invalid_otp': 'OTP must be 6 digits',
    'login.no_session': 'No valid login session',
    'login.env_not_ready': 'Environment not ready, please wait for initialization',
    'login.launching': 'Launching...',
    'login.wine_launched': 'Wine config launched',
    'login.launch_failed': 'Launch failed: {message}',
    'login.launch_error': 'Error launching game',
    'login.wine_config_failed': 'Cannot launch Wine config',
    'login.game_launched': 'Game launched',
    'login.game_running': 'Game running',
    'login.game_exit_abnormal': 'Game exited abnormally (Exit Code: {exitCode})',
    'login.game_exit_warning_title': 'Game Exited Abnormally',
    'login.preparing': 'Preparing...',
    'login.checking_updates': 'Checking for game updates...',
    'login.downloading_patches': 'Downloading patches',
    'login.download_progress': '{downloaded}/{total} MB',
    'login.download_speed': '{speed} MB/s',
    'login.time_remaining': 'Time remaining: {time}',
    'login.update_complete': 'Update complete',
    'login.updating': 'Update',
    'login.game_updating': 'Updating Game',
    'login.patch_progress': 'Patches',
    'login.threads': 'Threads',
    'login.remaining': 'ETA',
    'login.downloading_short': 'DL',
    'login.installing_short': 'Inst',
    'login.remaining_short': 'ETA',
    
    // Dalamud update
    'login.dalamud_checking': 'Checking Dalamud updates...',
    'login.dalamud_downloading': 'Downloading Dalamud...',
    'login.dalamud_extracting': 'Extracting Dalamud...',
    'login.dalamud_runtime': 'Downloading .NET Runtime...',
    'login.dalamud_assets': 'Downloading Dalamud assets...',
    'login.dalamud_verifying': 'Verifying assets...',
    'login.dalamud_complete': 'Dalamud update complete',
    'login.dalamud_failed': 'Dalamud update failed',
    
    'login.sub_crystal': 'Crystal Subscription',
    'login.sub_credit': 'Credit Card Subscription',
    'login.sub_free': 'Free Trial',
    'login.sub_unknown': 'Unknown',
    'login.time_less_1h': 'Less than 1 hour',
    'login.days': 'days',
    'login.hours': 'hours',
    'login.minutes': 'min',
    'login.seconds': 'sec',
    'login.sub_type': 'Subscription Type: ',
    'login.remain_time': 'Remaining Time: ',
    'login.remain_unlimited': 'Unlimited',
    'login.session_time': 'Session Obtained: ',
    'login.session_expired_warning': '⚠️ Session has exceeded 3 hours, please re-login to avoid launch failure',
    'login.init_env': 'Initializing environment...',
    'login.init_complete': '✓ Environment initialized',
    'login.init_failed': 'Initialization failed: {message}',
    'login.env_init_failed': 'Environment initialization failed',
    'login.backend_disconnected': 'Backend disconnected, please check backend service',
    'login.backend_failed': 'Backend connection failed',
    'login.connection_failed': 'Cannot establish connection',
    'login.game_setup.title': 'Game Directory Setup',
    'login.game_setup.description': 'First-time setup requires game directory configuration',
    'login.game_setup.existing': 'I have existing game',
    'login.game_setup.install': 'Install new game',
    'login.game_setup.select_existing': 'Select existing game directory',
    'login.game_setup.select_install': 'Select game installation location',
    'login.game_setup.error_select': 'Failed to select directory',
    'login.game_setup.error_invalid': 'Invalid game directory: {reason}',
    'login.game_setup.error_create': 'Failed to create game directory',
    'login.game_setup.error_general': 'Error occurred during setup',
    'login.game_setup.validation.not_exist': 'Directory does not exist',
    'login.game_setup.validation.missing_subdirs': 'Missing required subdirectories (game, boot)',
    
    // Progress messages
    'progress.checking': 'Checking Wine Prefix...',
    'progress.creating_prefix': 'Creating Wine Prefix...',
    'progress.installing_fonts': 'Installing fonts...',
    'progress.downloading_fonts': 'Downloading Wine fonts...',
    'progress.warming_up_gstreamer': 'Warming up GStreamer...',
    'progress.setting_locale': 'Setting locale...',
    'progress.configuring_media': 'Configuring MediaFoundation...',
    'progress.complete': 'Initialization complete',
    'progress.already_initialized': 'Wine already initialized',
    'progress.skip_windows': 'No initialization needed',
    
    // Error messages
    'error.auth_failed': 'Invalid username or password',
    'error.invalid_otp': 'Invalid OTP code',
    'error.captcha_failed': 'CAPTCHA verification failed, please retry',
    'error.network_error': 'Network error',
    'error.invalid_request': 'Invalid request format',
    'error.server_unavailable': 'Cannot connect to server, please check network',
    'error.unknown': 'Unknown error occurred',
    'error.init_failed': 'Initialization failed: {message}',
    'error.init_exception': 'Initialization exception: {message}',
    
    // API Error codes - Authentication
    'error.auth_invalid_credentials': 'Invalid username or password',
    'error.auth_invalid_otp': 'Invalid OTP format',
    'error.auth_session_expired': 'Session expired, please login again',
    
    // API Error codes - Game
    'error.game_path_not_configured': 'Game path not configured',
    'error.game_path_invalid': 'Invalid game path',
    'error.game_launch_failed': 'Failed to launch game',
    'error.game_already_running': 'Game is already running',
    
    // API Error codes - Update
    'error.update_check_failed': 'Failed to check for updates',
    'error.update_download_failed': 'Failed to download update',
    'error.update_install_failed': 'Failed to install update',
    
    // API Error codes - Config
    'error.config_load_failed': 'Failed to load configuration',
    'error.config_save_failed': 'Failed to save configuration',
    'error.config_invalid': 'Invalid configuration',
    
    // API Error codes - Wine
    'error.wine_init_failed': 'Wine initialization failed',
    'error.wine_config_failed': 'Wine configuration failed',
    'error.wine_tool_launch_failed': 'Failed to launch Wine tool',
    
    // API Error codes - Dalamud
    'error.dalamud_update_failed': 'Dalamud update failed',
    'error.dalamud_install_failed': 'Dalamud installation failed',
    'error.dalamud_inject_failed': 'Dalamud injection failed',
    
    // API Error codes - Environment
    'error.env_init_failed': 'Environment initialization failed',
    'error.download_failed': 'Wine download failed',
    'error.initialization_failed': 'Environment initialization failed',
    
    // API Error codes - System
    'error.internal_error': 'Internal server error',
    'error.validation_failed': 'Validation failed',
    'error.service_unavailable': 'Service temporarily unavailable',
    
    // App auto-update
    'app_update.checking': 'Checking for app updates...',
    'app_update.available_msg': 'Version {{version}} is available',
    'app_update.download': 'Download Update',
    'app_update.later': 'Later',
    'app_update.starting': 'Preparing download...',
    'app_update.downloading': 'Downloading update',
    'app_update.ready_msg': 'Version {{version}} is ready to install',
    'app_update.restart': 'Restart Now',
    'app_update.restart_later': 'Install on next launch',
    'app_update.reminder_available': '🔔 Update available',
    'app_update.reminder_ready': '✅ Update ready, click to restart',
    'app_update.whats_new': "📋 What's New",
    'rosetta.title': 'Rosetta 2 is required',
    'rosetta.description': 'The current Wine runtime requires Rosetta 2. Installation may take a few minutes; the Launcher will restart automatically when it is complete.',
    'rosetta.terms_prefix': 'By selecting “Install Rosetta and Restart”, you agree to Apple’s',
    'rosetta.terms_link': 'Software License Agreement',
    'rosetta.terms_suffix': '.',
    'rosetta.install_restart': 'Install Rosetta and Restart',
    'rosetta.installing': 'Installing Rosetta…',
    'rosetta.restarting': 'Restarting Launcher…',
    'rosetta.restart': 'Restart Launcher',
    'rosetta.install_failed': 'Rosetta could not be installed. Check your internet connection and try again.',
    'rosetta.invalid_request': 'The installation request is invalid. Restart the Launcher and try again.',
    'rosetta.install_in_progress': 'Rosetta installation is already in progress. Please wait.',
    'rosetta.not_ready': 'Complete the Rosetta installation before restarting the Launcher.',
    'rosetta.restart_in_progress': 'The Launcher is already restarting. Please wait.',
    'rosetta.restart_failed': 'Rosetta is installed, but the Launcher could not restart automatically. Fully quit and restart the Launcher.'
  }
};

class I18n {
  locale: string;
  translations: Record<string, Record<string, string>>;
  constructor() {
    // Default to Traditional Chinese; will be updated from config on init
    this.locale = 'zh-TW';
    this.translations = translations;
  }
  
  /**
   * Translate a key to current locale
   * @param {string} key - Translation key
   * @param {Object} params - Optional parameters for interpolation
   * @returns {string} Translated string
   */
  t(key: string, params: Record<string, string | number> = {}) {
    let text = this.translations[this.locale]?.[key] || key;
    
    // Simple parameter interpolation
    Object.keys(params).forEach(param => {
      text = text.replace(`{${param}}`, String(params[param]));
    });
    
    return text;
  }
  
  /**
   * Set current locale
   * @param {string} locale - Locale code (zh-TW or en-US)
   */
  setLocale(locale: string) {
    if (!this.translations[locale]) {
      console.warn(`Locale ${locale} not supported, falling back to zh-TW`);
      locale = 'zh-TW';
    }
    
    this.locale = locale;
    
    // Update all elements with data-i18n attribute
    this.updateElements();
    
    // Dispatch event for manual listeners
    window.dispatchEvent(new CustomEvent('locale-changed', { 
      detail: { locale } 
    }));
  }
  
  /**
   * Get current locale
   * @returns {string} Current locale code
   */
  getLocale() {
    return this.locale;
  }
  
  /**
   * Update all elements with data-i18n attribute
   */
  updateElements() {
    document.querySelectorAll('[data-i18n]').forEach(element => {
      const key = element.getAttribute('data-i18n');
      if (key === null) return;
      const optionsStr = element.getAttribute('data-i18n-options');
      const options = optionsStr ? JSON.parse(optionsStr) : undefined;
      const translated = this.t(key, options);
      
      // Always update text content
      element.textContent = translated;
      
      // Also update specific attribute if specified
      const attr = element.getAttribute('data-i18n-attr');
      if (attr) {
        const [attrName, attrKey] = attr.split(':');
        element.setAttribute(attrName, this.t(attrKey || key));
      }
    });

    // Update placeholder attributes
    document.querySelectorAll<HTMLInputElement>('[data-i18n-placeholder]').forEach(element => {
      const key = element.getAttribute('data-i18n-placeholder');
      if (key !== null) element.placeholder = this.t(key);
    });
  }
  
  /**
   * Initialize i18n for the page
   */
  init() {
    // Update all translatable elements on page load
    this.updateElements();
    
    // Watch for dynamically added elements
    const observer = new MutationObserver((mutations) => {
      mutations.forEach((mutation) => {
        mutation.addedNodes.forEach((node) => {
          if (node instanceof Element && node.hasAttribute('data-i18n')) {
            const key = node.getAttribute('data-i18n');
            if (key !== null) node.textContent = this.t(key);
          }
        });
      });
    });
    
    observer.observe(document.body, {
      childList: true,
      subtree: true
    });
  }
}

// Export singleton instance
const i18n = new I18n();

export default i18n;
