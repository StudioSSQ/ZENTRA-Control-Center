import { useCallback, useEffect, useState } from 'react';
import { callNative, loadSettingsBundle, saveSettings } from '../lib/prototypeBridge';
import type { AppearanceSettings, GeneralSettings, SettingsBundle } from '../types';

function fallbackBundle(): SettingsBundle {
  return {
    appVersion: '2.1.1.0',
    general: {
      schemaVersion: 1,
      language: 'pt-BR',
      showTooltips: true,
      closeBehavior: 'exit',
      diagnosticsEnabled: false,
      diagnosticsLevel: 'info',
      onboardingCompleted: false,
      termsAcceptedVersion: '',
      lastSeenVersion: '',
      migrationBackupCompleted: false,
      whatsNewDisabled: false,
    },
    appearance: { schemaVersion: 1, theme: 'dark', accentColor: '#8b5cf6' },
    startup: {
      supported: false,
      uiRegistered: false,
      entryName: 'ZENTRA Control Center',
      command: '',
      coreStartupSupported: false,
      desktopShortcutSupported: false,
      detail: 'Prévia web: recursos do Windows indisponíveis.',
    },
    storage: {
      root: 'Prévia web — sem pasta de dados nativa',
      exists: false,
      accessState: 'unavailable',
      accessDetail: 'A persistência local só funciona no aplicativo instalado no computador.',
      totalBytes: 0,
      entries: [],
      logFileBytes: 0,
      logEnabled: false,
      backupCount: 0,
      backupsDir: '',
      logsDir: '',
      exportsDir: '',
      manifestsDir: '',
    },
    warnings: [],
  };
}

export function useSettingsBundle() {
  const [bundle, setBundle] = useState<SettingsBundle | null>(null);
  const [nativeAvailable, setNativeAvailable] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    const result = await loadSettingsBundle();
    if (result.ok) {
      setBundle(result.data);
      setNativeAvailable(true);
      return true;
    }
    setBundle((previous) => previous ?? fallbackBundle());
    setNativeAvailable(false);
    return false;
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const updateGeneral = useCallback(
    async (patch: Partial<GeneralSettings>): Promise<boolean> => {
      if (!bundle) return false;
      setSaveError(null);
      setSaving(true);
      const next: GeneralSettings = { ...bundle.general, ...patch };
      const result = await saveSettings(next, bundle.appearance);
      setSaving(false);
      if (result.ok) {
        setBundle(result.data);
        setNativeAvailable(true);
        return true;
      }
      setSaveError(result.error);
      return false;
    },
    [bundle],
  );

  const updateAppearance = useCallback(
    async (patch: Partial<AppearanceSettings>): Promise<boolean> => {
      if (!bundle) return false;
      setSaveError(null);
      setSaving(true);
      const next: AppearanceSettings = { ...bundle.appearance, ...patch };
      const result = await saveSettings(bundle.general, next);
      setSaving(false);
      if (result.ok) {
        setBundle(result.data);
        setNativeAvailable(true);
        return true;
      }
      setSaveError(result.error);
      return false;
    },
    [bundle],
  );

  const createDesktopShortcut = useCallback(async (): Promise<boolean> => {
    const result = await callNative<string>('create_desktop_shortcut');
    return result.ok;
  }, []);

  return {
    bundle,
    nativeAvailable,
    saving,
    saveError,
    reload,
    createDesktopShortcut,
    updateGeneral,
    updateAppearance,
    clearSaveError: useCallback(() => setSaveError(null), []),
  };
}
