import i18n from '../i18n/index.ts';
import { showAlert, showConfirmation } from './notice.ts';

export async function chooseGameDirectory(initialPath?: string): Promise<string | null> {
  const t = (key: string, values?: Record<string, string>) => i18n.t('login.game_setup.' + key, values);
  try {
    while (true) {
      let path: string;
      if (initialPath) {
        path = initialPath;
        initialPath = undefined;
      } else {
        const selected = await window.xivtc.selectDirectory({
          title: t('choose'), buttonLabel: i18n.t('button.select'),
        });
        if (selected.canceled) return null;
        if (!selected.success || typeof selected.path !== 'string' || !selected.path) {
          await showAlert(t('error_select'), { kind: 'error' });
          return null;
        }
        path = selected.path;
      }

      const validation = await window.xivtc.validateGameDirectory(path);
      if (validation.valid) return path;
      if (validation.reason !== 'missing_subdirs' && validation.reason !== 'partial') {
        const reason = validation.reason === 'not_found' ? 'validation.not_exist'
          : validation.reason === 'inaccessible' ? 'validation.inaccessible' : 'validation.invalid';
        await showAlert(t('error_invalid', { reason: t(reason) }), { kind: 'warning' });
        return null;
      }

      const partial = validation.reason === 'partial';
      const confirmed = await showConfirmation(
        t(partial ? 'partial_description' : 'missing_description', { path }),
        t(partial ? 'partial_title' : 'missing_title'),
        t('install'),
        t('choose_again'),
      );
      if (confirmed === null) return null;
      if (!confirmed) continue;

      const created = await window.xivtc.createDirectory(path);
      if (created.success) return path;
      await showAlert(t('error_create'), { kind: 'error' });
      return null;
    }
  } catch (error) {
    console.error('[GameSetup] Failed to set game directory:', error);
    await showAlert(t('error_general'), { kind: 'error' });
    return null;
  }
}
