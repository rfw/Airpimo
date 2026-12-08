import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defaultSettings, defaultSnapshot, showRestartPrompt } from '../src/domain/state.ts';
import { translate } from '../src/lib/i18n.ts';
const read = name => readFileSync(resolve(import.meta.dirname, '..', name), 'utf8');

test('system login launch defaults off independently of receiver startup, including old settings', () => {
  assert.equal(defaultSettings.launch_at_login, false);
  assert.equal(defaultSettings.auto_start, true);
  const settings = read('src-tauri/src/settings.rs');
  assert.match(settings, /#\[serde\(default\)\]\s+pub launch_at_login: bool/);
  assert.match(settings, /auto_start: true, launch_at_login: false/);
  assert.match(settings, /assert!\(!settings\.launch_at_login\)/);
  assert.match(read('src-tauri/src/lib.rs'), /should_start=core\.settings\(\)\.auto_start/);
});

test('login switch is a config draft, committed by Save without receiver restart', () => {
  const view = read('src/components/AirpimoSettingsDialog.tsx');
  assert.match(view, /id="airpimo-panel-config"[\s\S]*?aria-label=\{t\("开机启动"\)\}\s+checked=\{draft\.launch_at_login\}[\s\S]*?launch_at_login: value/);
  assert.match(read('src/App.tsx'), /desktop\.save\(\{ \.\.\.draft,/);
  const snapshot = { ...defaultSnapshot, process_running: true, applied_device_name: defaultSettings.device_name,
    applied_fps: defaultSettings.fps, applied_uxplay_args: defaultSettings.uxplay_args,
    settings: { ...defaultSettings, launch_at_login: true } };
  assert.equal(showRestartPrompt(snapshot), false);
  for (const lang of ['en', 'zh-TW', 'ja-JP', 'ko-KR']) {
    assert.notEqual(translate('登录系统后自动启动 Airpimo', lang), '登录系统后自动启动 Airpimo');
    assert.notEqual(translate('保存开机启动设置失败', lang), '保存开机启动设置失败');
  }
});

test('native login registration is per-user, removable and uses the main executable', () => {
  const native = read('src-tauri/src/autostart.rs');
  assert.match(native, /HKEY_CURRENT_USER/);
  assert.ok(native.includes('Software\\Microsoft\\Windows\\CurrentVersion\\Run'));
  assert.match(native, /const NAME: &str = "Airpimo"/);
  assert.match(native, /current_exe\(\)/);
  assert.match(native, /command\.push\(exe\.as_os_str\(\)\)/);
  assert.match(native, /delete_value\(NAME\)/);
  assert.match(native, /Library\/LaunchAgents\/com\.airpimo\.desktop\.autostart\.plist/);
  assert.match(native, /RunAtLoad/);
  assert.match(native, /remove_file\(path\)/);
  assert.doesNotMatch(native, /Command::new|powershell\.exe|cmd\.exe/);
  const receiver = read('src-tauri/src/receiver.rs');
  assert.match(receiver, /autostart::is_enabled\(\)/);
  assert.match(receiver, /inner\.settings\.launch_at_login != next\.launch_at_login/);
  assert.match(receiver, /autostart::change\(next\.launch_at_login\)[\s\S]*?settings::save\(&self\.settings_path, &next\)[\s\S]*?previous\.restore\(\)/);
  assert.match(read('src-tauri/Cargo.toml'), /winreg = "=0\.55\.0"/);
  const lock = read('src-tauri/Cargo.lock');
  assert.match(lock, /name = "airpimo"[\s\S]*?"winreg",\s*\]/);
  assert.match(lock, /name = "winreg"\r?\nversion = "0\.55\.0"/);
});
