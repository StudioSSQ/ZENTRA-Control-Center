import { createContext, useContext } from 'react';
import type {
  AppearanceSettings,
  GeneralSettings,
  Language,
  SectionId,
  SettingsBundle,
  SettingsCategoryId,
} from '../../types';

export interface SettingsContextValue {
  lang: Language;
  tr: (pt: string, en: string) => string;
  bundle: SettingsBundle;
  nativeAvailable: boolean;
  saving: boolean;
  saveError: string | null;
  clearSaveError: () => void;
  updateGeneral: (patch: Partial<GeneralSettings>) => Promise<boolean>;
  updateAppearance: (patch: Partial<AppearanceSettings>) => Promise<boolean>;
  reload: () => Promise<boolean>;
  createDesktopShortcut: () => Promise<boolean>;
  setCategory: (category: SettingsCategoryId) => void;
  goToSection: (section: SectionId) => void;
}

export const SettingsContext = createContext<SettingsContextValue | null>(null);

export function useSettings(): SettingsContextValue {
  const value = useContext(SettingsContext);
  if (!value) {
    throw new Error('useSettings precisa estar dentro de SettingsContext.Provider');
  }
  return value;
}
