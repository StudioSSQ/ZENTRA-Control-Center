import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  Cable,
  CircleAlert,
  Database,
  Download,
  FileText,
  History,
  Layers,
  Monitor,
  Moon,
  Server,
  Settings as SettingsIcon,
  Stethoscope,
  Sun,
} from 'lucide-react';
import { loadLegalDocument } from '../../lib/prototypeBridge';
import { WhatsNewDialog } from '../onboarding/WhatsNewDialog';
import type {
  AppearanceSettings,
  GeneralSettings,
  Language,
  LegalDocument,
  SectionId,
  SettingsBundle,
  SettingsCategoryId,
} from '../../types';
import { DataBackupPanel } from './DataBackupPanel';
import { DiagnosticsPanel } from './DiagnosticsPanel';
import { GeneralPanel } from './GeneralPanel';
import { RoutingPanel } from './RoutingPanel';
import { SettingsContext, useSettings, type SettingsContextValue } from './SettingsContext';
import { Button, Card, Notice, PanelHead, StatusPill } from './SettingsUi';
import styles from './Settings.module.css';

const DEFAULT_ACCENT = '#8b5cf6';

interface SettingsViewProps {
  settings: {
    bundle: SettingsBundle | null;
    nativeAvailable: boolean;
    saving: boolean;
    saveError: string | null;
    clearSaveError: () => void;
    reload: () => Promise<boolean>;
    createDesktopShortcut: () => Promise<boolean>;
    updateGeneral: (patch: Partial<GeneralSettings>) => Promise<boolean>;
    updateAppearance: (patch: Partial<AppearanceSettings>) => Promise<boolean>;
  };
  category: SettingsCategoryId;
  onCategoryChange: (category: SettingsCategoryId) => void;
  onNavigate: (section: SectionId) => void;
  scrollResetSignal?: number;
}

interface CategoryMeta {
  id: SettingsCategoryId;
  pt: string;
  en: string;
  icon: typeof SettingsIcon;
  badge?: 'link' | 'later';
}

const CATEGORIES: CategoryMeta[] = [
  { id: 'general', pt: 'Geral', en: 'General', icon: SettingsIcon },
  { id: 'appearance', pt: 'Aparência', en: 'Appearance', icon: Monitor },
  { id: 'data', pt: 'Dados e backups', en: 'Data and backups', icon: Database },
  { id: 'providers', pt: 'Provedores', en: 'Providers', icon: Server, badge: 'link' },
  { id: 'apps', pt: 'Aplicativos conectados', en: 'Connected apps', icon: Cable, badge: 'link' },
  { id: 'routing', pt: 'Roteamento', en: 'Routing', icon: Layers },
  { id: 'diagnostics', pt: 'Diagnóstico', en: 'Diagnostics', icon: Stethoscope },
  { id: 'updates', pt: 'Atualizações', en: 'Updates', icon: Download },
  { id: 'about', pt: 'Sobre', en: 'About', icon: FileText },
];

const LEGAL_DOCS: Array<{ id: string; pt: string; en: string }> = [
  { id: 'terms', pt: 'Termos de utilização', en: 'Terms of use' },
  { id: 'privacy', pt: 'Política de privacidade', en: 'Privacy policy' },
  { id: 'licenses', pt: 'Licenças de software', en: 'Software licenses' },
];

export function SettingsView({
  settings,
  category,
  onCategoryChange,
  onNavigate,
  scrollResetSignal = 0,
}: SettingsViewProps) {
  const panelScrollRef = useRef<HTMLDivElement>(null);
  const bundle = settings.bundle;
  const lang: Language = bundle?.general.language === 'en' ? 'en' : 'pt-BR';
  const tr = useCallback((pt: string, en: string) => (lang === 'en' ? en : pt), [lang]);

  // Cada categoria comeca no topo: o painel tem rolagem propria e e
  // reposicionado antes da pintura sempre que a categoria muda (ou quando a
  // propria secao e reaberta pela sidebar). A pagina externa nao e tocada.
  useLayoutEffect(() => {
    const panel = panelScrollRef.current;
    if (panel) panel.scrollTop = 0;
  }, [category, scrollResetSignal]);

  const selectCategory = useCallback(
    (next: SettingsCategoryId) => {
      onCategoryChange(next);
      const panel = panelScrollRef.current;
      if (panel && next === category) panel.scrollTop = 0;
    },
    [category, onCategoryChange],
  );

  const contextValue = useMemo<SettingsContextValue | null>(() => {
    if (!bundle) return null;
    return {
      lang,
      tr,
      bundle,
      nativeAvailable: settings.nativeAvailable,
      saving: settings.saving,
      saveError: settings.saveError,
      clearSaveError: settings.clearSaveError,
      updateGeneral: settings.updateGeneral,
      updateAppearance: settings.updateAppearance,
      reload: settings.reload,
      createDesktopShortcut: settings.createDesktopShortcut,
      setCategory: onCategoryChange,
      goToSection: onNavigate,
    };
  }, [
    bundle,
    lang,
    tr,
    settings.nativeAvailable,
    settings.saving,
    settings.saveError,
    settings.clearSaveError,
    settings.updateGeneral,
    settings.updateAppearance,
    settings.reload,
    settings.createDesktopShortcut,
    onCategoryChange,
    onNavigate,
  ]);

  if (!bundle || !contextValue) {
    return (
      <p className={styles.panelLoading}>
        {tr('Carregando configurações…', 'Loading settings…')}
      </p>
    );
  }

  const visualProfile = bundle.storage.entries.find((entry) => entry.key === 'visualProfile');

  return (
    <SettingsContext.Provider value={contextValue}>
      <div className={styles.shell}>
        <nav
          className={styles.catNav}
          aria-label={tr('Categorias de configuração', 'Settings categories')}
        >
          <span className={styles.catNavLabel}>{tr('Configurações', 'Settings')}</span>
          {CATEGORIES.map((item) => {
            const Icon = item.icon;
            const active = item.id === category;
            return (
              <button
                key={item.id}
                type="button"
                className={`${styles.catItem} ${active ? styles.catItemActive : ''}`}
                aria-current={active ? 'true' : undefined}
                aria-controls="settings-panel-scroll"
                onClick={() => selectCategory(item.id)}
              >
                <Icon size={15} strokeWidth={1.9} aria-hidden="true" />
                <span className={styles.catText}>{lang === 'en' ? item.en : item.pt}</span>
                {item.badge ? (
                  <span className={styles.catBadge}>
                    {item.badge === 'link' ? tr('atalho', 'shortcut') : tr('futuro', 'later')}
                  </span>
                ) : null}
              </button>
            );
          })}
        </nav>

        <div
          ref={panelScrollRef}
          id="settings-panel-scroll"
          className={styles.panelScroll}
          role="region"
          aria-label={tr('Conteúdo da categoria', 'Category content')}
          tabIndex={0}
        >
        <div className={styles.panel}>
          {settings.saveError ? (
            <Notice tone="error" icon={<CircleAlert size={15} strokeWidth={2} aria-hidden="true" />}>
              {settings.saveError}{' '}
              <button type="button" className={styles.linkButton} onClick={settings.clearSaveError}>
                {tr('Fechar aviso', 'Dismiss')}
              </button>
            </Notice>
          ) : null}

          {category === 'general' ? <GeneralPanel /> : null}
          {category === 'data' ? <DataBackupPanel /> : null}
          {category === 'diagnostics' ? <DiagnosticsPanel /> : null}

          {category === 'appearance' ? (
            <AppearancePanel
              theme={bundle.appearance.theme}
              accent={bundle.appearance.accentColor}
              profilePath={visualProfile ? visualProfile.relativePath : 'appearance.json'}
              profileBytes={visualProfile ? visualProfile.bytes : 0}
              profileExists={visualProfile ? visualProfile.exists : false}
            />
          ) : null}

          {category === 'providers' ? (
            <ShortcutPanel
              title={tr('Provedores', 'Providers')}
              description={tr(
                'Gerencie os provedores que o Core pode usar: cadastro, credencial protegida, aliases de modelo e teste de conexão.',
                'Manage the providers the Core can use: registration, protected credential, model aliases and connection test.',
              )}
              facts={[
                tr('Cadastro, edição e credencial ficam na área Provedores.', 'Add, edit and credential are in the Providers area.'),
                tr('A ordem dos provedores define a cadeia usada pelo Core.', 'The provider order defines the chain used by the Core.'),
                tr('O teste de conexão verifica o endereço e a credencial do provedor.', 'The connection test checks the provider address and credential.'),
              ]}
              actionLabel={tr('Ir para a tabela de provedores', 'Go to provider table')}
              onAction={() => onNavigate('providers')}
            />
          ) : null}

          {category === 'apps' ? (
            <ShortcutPanel
              title={tr('Aplicativos conectados', 'Connected apps')}
              description={tr(
                'A detecção real de aplicativos de IA instalados é processada localmente e aparece na seção Aplicativos do painel.',
                'Real detection of installed AI applications is processed locally and appears in the Applications section of the dashboard.',
              )}
              facts={[
                tr('Detecção, versão e verificação real da API local do aplicativo.', 'Detection, version and real local API check of the application.'),
                tr('Detecção e versão identificadas; conexão ainda não implementada.', 'Detection and version identified; connection not implemented yet.'),
                tr('Aplicativos adicionados externamente estão disponíveis nesta versão.', 'Externally added applications are available in this version.'),
              ]}
              actionLabel={tr('Ir para Aplicativos', 'Go to Applications')}
              onAction={() => onNavigate('clients')}
            />
          ) : null}

          {category === 'routing' ? <RoutingPanel /> : null}

          {category === 'updates' ? <UpdatesPanel version={bundle.appVersion} /> : null}
          {category === 'about' ? <AboutPanel version={bundle.appVersion} /> : null}
        </div>
        </div>
      </div>
    </SettingsContext.Provider>
  );
}

function AppearancePanel({
  theme,
  accent,
  profilePath,
  profileBytes,
  profileExists,
}: {
  theme: string;
  accent: string;
  profilePath: string;
  profileBytes: number;
  profileExists: boolean;
}) {
  const { tr, bundle, updateAppearance, saving } = useSettings();
  const activeTheme = theme === 'light' ? 'light' : 'dark';
  const themeLabel = activeTheme === 'light' ? tr('Claro', 'Light') : tr('Escuro', 'Dark');
  const [accentColor, setAccentColorState] = useState(accent);

  const changeTheme = async (next: 'dark' | 'light') => {
    if (saving || next === activeTheme) return;
    await updateAppearance({ theme: next });
  };

  const changeAccent = async (next: string) => {
    if (saving) return;
    setAccentColorState(next);
    await updateAppearance({ accentColor: next });
  };

  return (
    <>
      <PanelHead
        title={tr('Aparência', 'Appearance')}
        description={tr(
          'Perfil visual gravado separadamente das preferências gerais, para poder ser incluído ou restaurado de forma independente.',
          'Visual profile stored separately from general preferences, so it can be included or restored independently.',
        )}
      />

      <Card
        title={tr('Tema', 'Theme')}
        description={tr(
          'Escolha entre o tema escuro e o tema claro. A mudança é aplicada na hora e fica gravada para as próximas aberturas.',
          'Choose between the dark theme and the light theme. The change applies immediately and is saved for the next openings.',
        )}
        aside={<StatusPill tone="ok">{themeLabel}</StatusPill>}
      >
        <div
          className={styles.choiceList}
          role="group"
          aria-label={tr('Tema da interface', 'Interface theme')}
        >
          <button
            type="button"
            className={`${styles.choice} ${activeTheme === 'dark' ? styles.choiceActive : ''} ${saving ? styles.choiceDisabled : ''}`}
            aria-pressed={activeTheme === 'dark'}
            disabled={saving}
            onClick={() => void changeTheme('dark')}
          >
            <Moon size={18} strokeWidth={1.9} aria-hidden="true" />
            <span className={styles.choiceText}>
              <strong>{tr('Escuro', 'Dark')}</strong>
              <small>{tr('Fundo escuro com acento violeta.', 'Dark background with violet accent.')}</small>
            </span>
          </button>
          <button
            type="button"
            className={`${styles.choice} ${activeTheme === 'light' ? styles.choiceActive : ''} ${saving ? styles.choiceDisabled : ''}`}
            aria-pressed={activeTheme === 'light'}
            disabled={saving}
            onClick={() => void changeTheme('light')}
          >
            <Sun size={18} strokeWidth={1.9} aria-hidden="true" />
            <span className={styles.choiceText}>
              <strong>{tr('Claro', 'Light')}</strong>
              <small>{tr('Fundo claro com texto escuro e acento violeta.', 'Light background with dark text and violet accent.')}</small>
            </span>
          </button>
        </div>

        <dl className={styles.factGrid}>
          <div>
            <dt>{tr('Tema atual', 'Current theme')}</dt>
            <dd>{themeLabel}</dd>
          </div>
          <div>
            <dt>{tr('Cor de destaque', 'Accent color')}</dt>
            <dd className={styles.mono}>{accent}</dd>
          </div>
          <div>
            <dt>{tr('Arquivo do perfil', 'Profile file')}</dt>
            <dd className={styles.mono}>{profilePath}</dd>
          </div>
          <div>
            <dt>{tr('Estado do arquivo', 'File state')}</dt>
            <dd>
              {profileExists
                ? tr('gravado no disco', 'written to disk')
                : tr('ainda não gravado', 'not written yet')}
              {profileExists ? ` • ${profileBytes} B` : ''}
            </dd>
          </div>
        </dl>

        <p className={styles.inlineNote}>
          {tr('Localização da pasta de dados:', 'Data folder location:')}{' '}
          <code className={styles.mono}>{bundle.storage.root}</code>
        </p>
      </Card>

      <Card
        title={tr('Cor de destaque', 'Accent color')}
        description={tr(
          'Escolha a cor de destaque da interface. A mudança e aplicada na hora e fica gravada para as proximas aberturas.',
          'Choose the interface accent color. The change applies immediately and is saved for the next openings.',
        )}
      >
        <div className={styles.accentRow}>
          <label className={styles.accentLabel}>{tr('Cor atual', 'Current color')}</label>
          <input
            type="color"
            value={accentColor}
            onChange={(event) => void changeAccent(event.target.value)}
            disabled={saving}
            aria-label={tr('Seletor de cor de destaque', 'Accent color picker')}
            title={accentColor}
          />
          <span className={styles.accentValue}>{accentColor}</span>
        </div>
        <div className={styles.accentSwatches}>
          {['#8b5cf6', '#3b82f6', '#22c55e', '#f59e0b', '#ef4444', '#ec4899'].map((swatch) => (
            <button
              key={swatch}
              type="button"
              className={`${styles.swatch} ${
                accentColor.toLowerCase() === swatch.toLowerCase() ? styles.swatchActive : ''
              } ${saving ? styles.swatchDisabled : ''}`}
              aria-label={swatch}
              aria-pressed={accentColor.toLowerCase() === swatch.toLowerCase()}
              disabled={saving}
              onClick={() => void changeAccent(swatch)}
              style={{ backgroundColor: swatch }}
            />
          ))}
          <button
            type="button"
            className={`${styles.swatch} ${styles.swatchReset} ${saving ? styles.swatchDisabled : ''}`}
            aria-label={tr('Restaurar padrao', 'Restore default')}
            disabled={saving}
            onClick={() => void changeAccent(DEFAULT_ACCENT)}
          >
            {tr('Padrao', 'Default')}
          </button>
        </div>
        <p className={styles.inlineNote}>
          {tr('Escolha o padrao violeta no tema claro para usar o acento proprio do tema.', 'Choose the default violet in the light theme to use the theme’s own accent.')}{' '}
          {tr('Cores muito claras podem reduzir o contraste; ajuste manual se necessario.', 'Very light colors may reduce contrast; adjust manually if needed.')}
        </p>
      </Card>
    </>
  );
}

function ShortcutPanel({
  title,
  description,
  facts,
  actionLabel,
  onAction,
}: {
  title: string;
  description: string;
  facts: string[];
  actionLabel?: string;
  onAction?: () => void;
}) {
  const { tr } = useSettings();
  return (
    <>
      <PanelHead title={title} description={description} />
      <div className={styles.placeholder}>
        <ul>
          {facts.map((fact) => (
            <li key={fact}>{fact}</li>
          ))}
        </ul>
        {actionLabel && onAction ? (
          <div className={styles.placeholderActions}>
            <Button variant="primary" onClick={onAction}>
              {actionLabel}
            </Button>
            <span className={styles.inlineNote}>
              {tr('A seção de destino rola até o conteúdo real.', 'The target section scrolls to the real content.')}
            </span>
          </div>
        ) : (
          <p className={styles.inlineNote}>
            {tr('Não há controles adicionais nesta seção nesta etapa.', 'No additional controls are shown in this section at this stage.')}
          </p>
        )}
      </div>
    </>
  );
}

function UpdatesPanel({ version }: { version: string }) {
  const { tr } = useSettings();
  return (
    <>
      <PanelHead
        title={tr('Atualizações', 'Updates')}
        description={tr(
          'Versão instalada, canais e migração futura da versão anterior. Nenhuma verificação automática de rede existe nesta versão.',
          'Installed version, channels and future migration from the previous version. No automatic network check exists in this version.',
        )}
      />
      <Card
        title={tr('Versão instalada', 'Installed version')}
        description={tr(
          'Valores reais lidos da camada nativa do aplicativo.',
          'Real values read from the application native layer.',
        )}
        aside={<StatusPill tone="ok">{version}</StatusPill>}
      >
        <dl className={styles.factGrid}>
          <div>
            <dt>{tr('Identidade pública', 'Public identity')}</dt>
            <dd>{version}</dd>
          </div>
          <div>
            <dt>{tr('Versão interna', 'Internal version')}</dt>
            <dd className={styles.mono}>2.1.0</dd>
          </div>
          <div>
            <dt>{tr('Canal', 'Channel')}</dt>
            <dd>{tr('Local', 'Local')}</dd>
          </div>
          <div>
            <dt>{tr('Verificação automática', 'Automatic check')}</dt>
            <dd>{tr('Não implementada', 'Not implemented')}</dd>
          </div>
        </dl>
        <Notice tone="warn" icon={<CircleAlert size={15} strokeWidth={2} aria-hidden="true" />}>
          {tr(
            'A migração da versão antiga acontece no onboarding. A verificação automática de atualizações ainda não está implementada. Nenhum download é feito por este aplicativo.',
            'Migration from the previous version happens during onboarding. Automatic update checking is not implemented yet. This application performs no download.',
          )}
        </Notice>
      </Card>
    </>
  );
}

function AboutPanel({ version }: { version: string }) {
  const { tr, lang, bundle, reload } = useSettings();
  const [openDoc, setOpenDoc] = useState<LegalDocument | null>(null);
  const [docError, setDocError] = useState<string | null>(null);
  const [loadingDoc, setLoadingDoc] = useState<string | null>(null);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);

  const openLegal = async (id: string) => {
    setDocError(null);
    setLoadingDoc(id);
    const result = await loadLegalDocument(id, lang);
    setLoadingDoc(null);
    if (!result.ok) {
      setOpenDoc(null);
      setDocError(result.error);
      return;
    }
    setOpenDoc(result.data);
  };

  return (
    <>
      <PanelHead
        title={tr('Sobre', 'About')}
        description={tr(
          'Identidade do produto, documentos legais e limites desta versão.',
          'Product identity, legal documents and the limits of this version.',
        )}
      />

      <Card
        title={tr('ZENTRA Control Center', 'ZENTRA Control Center')}
        description={tr(
          'Plataforma desktop local de gerenciamento, conectividade e continuidade de trabalho com inteligência artificial.',
          'Local desktop platform for management, connectivity and AI work continuity.',
        )}
        aside={<StatusPill tone="warn">{version}</StatusPill>}
      >
        <dl className={styles.factGrid}>
          <div>
            <dt>{tr('Tipo', 'Type')}</dt>
            <dd>{tr('Aplicativo local para Windows', 'Local app for Windows')}</dd>
          </div>
          <div>
            <dt>{tr('Modo', 'Mode')}</dt>
            <dd>{tr('Versão estável', 'Stable version')}</dd>
          </div>
          <div>
            <dt>{tr('Telemetria', 'Telemetry')}</dt>
            <dd>{tr('Nenhuma', 'None')}</dd>
          </div>
          <div>
            <dt>{tr('Publicação', 'Publishing')}</dt>
            <dd>{tr('Nenhum push, tag ou release', 'No push, tag or release')}</dd>
          </div>
        </dl>
      </Card>

      <Card
        title={tr('Novidades', 'What’s New')}
        description={tr(
          'Resumo das mudanças desta versão e histórico das versões anteriores.',
          'Summary of this version’s changes and history of previous versions.',
        )}
        aside={<StatusPill tone="warn">{version}</StatusPill>}
      >
        <div className={styles.placeholderActions}>
          <Button
            icon={<History size={14} strokeWidth={2} aria-hidden="true" />}
            onClick={() => setWhatsNewOpen(true)}
          >
            {tr('Ver novidades', 'View What’s New')}
          </Button>
          <span className={styles.inlineNote}>
            {tr(
              `Última versão vista: ${bundle.general.lastSeenVersion || 'nenhuma'}`,
              `Last seen version: ${bundle.general.lastSeenVersion || 'none'}`,
            )}
          </span>
        </div>
      </Card>

      <Card
        title={tr('Documentos legais', 'Legal documents')}
        description={tr(
          'Lidos dos arquivos incluídos no aplicativo, sem rede.',
          'Read from files bundled with the application, without network.',
        )}
      >
        <div className={styles.placeholderActions}>
          {LEGAL_DOCS.map((doc) => (
            <Button
              key={doc.id}
              icon={<FileText size={14} strokeWidth={2} aria-hidden="true" />}
              disabled={loadingDoc !== null}
              onClick={() => void openLegal(doc.id)}
            >
              {loadingDoc === doc.id ? tr('Abrindo…', 'Opening…') : lang === 'en' ? doc.en : doc.pt}
            </Button>
          ))}
        </div>

        {docError ? (
          <Notice tone="warn" icon={<CircleAlert size={15} strokeWidth={2} aria-hidden="true" />}>
            {docError}
          </Notice>
        ) : null}

        {openDoc ? (
          <div className={styles.legalCard}>
            <div className={styles.legalMeta}>
              <div>
                <span className={styles.eyebrow}>{openDoc.id}</span>
                <h4>{openDoc.title}</h4>
              </div>
              <StatusPill tone="muted">{openDoc.updatedAt}</StatusPill>
            </div>
            <pre className={styles.legalBody}>{openDoc.content}</pre>
          </div>
        ) : (
          <p className={styles.emptyText}>
            {tr(
              'Selecione um documento para ler o conteúdo completo.',
              'Select a document to read the full content.',
            )}
          </p>
        )}
      </Card>

      {whatsNewOpen ? (
        <WhatsNewDialog
          lang={lang}
          initialDisabled={bundle.general.whatsNewDisabled}
          onClose={() => setWhatsNewOpen(false)}
          onSaved={reload}
        />
      ) : null}
    </>
  );
}
