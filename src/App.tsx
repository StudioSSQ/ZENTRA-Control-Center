import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Layers, Plug, RefreshCw, Server } from 'lucide-react';
import { ActivityFeed } from './components/ActivityFeed';
import { ConnectedApps } from './components/ConnectedApps';
import { CoreCard } from './components/CoreCard';
import { OnboardingFlow, type OnboardingStage } from './components/onboarding/OnboardingFlow';
import { SplashScreen } from './components/onboarding/SplashScreen';
import { ProviderTable } from './components/ProviderTable';
import { SettingsView } from './components/settings/SettingsView';
import { Sidebar } from './components/Sidebar';
import { StatCard } from './components/StatCard';
import { Topbar } from './components/Topbar';
import { useSettingsBundle } from './hooks/useSettingsBundle';
import {
  getCoreStatus,
  listProviders,
  loadOnboardingState,
  loadPrototypeInfo,
  loadSplashContext,
  openExternalLink,
  readDiagnostics,
} from './lib/prototypeBridge';
import type {
  CoreStatusView,
  LogsView,
  OnboardingState,
  PrototypeInfo,
  ProviderView,
  SectionId,
  SettingsCategoryId,
  SplashContext,
} from './types';
import styles from './App.module.css';

// Acento de destaque: quando a cor nao e o padrao (#8b5cf6), sobrescreve as
// variaveis CSS inline --accent, --accent-2 e --accent-hover no elemento raiz.
// Quando e o padrao, remove as propriedades inline para deixar os tokens do
// tema (global.css) mandarem.
const DEFAULT_ACCENT = '#8b5cf6';

// Versao exibida enquanto a camada nativa ainda nao respondeu.
const FALLBACK_APP_VERSION = '2.1.0.0';

function formatClock(date = new Date()): string {
  return date.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
}

function parseHex(hex: string): { r: number; g: number; b: number } | null {
  const m = /^#([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})$/.exec(hex);
  if (!m) return null;
  return { r: parseInt(m[1], 16), g: parseInt(m[2], 16), b: parseInt(m[3], 16) };
}

function mixWith(hex: string, target: number, t: number): string {
  const c = parseHex(hex);
  if (!c) return hex;
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  const r = clamp(c.r * (1 - t) + target * t);
  const g = clamp(c.g * (1 - t) + target * t);
  const b = clamp(c.b * (1 - t) + target * t);
  const to2 = (v: number) => v.toString(16).padStart(2, '0');
  return `#${to2(r)}${to2(g)}${to2(b)}`;
}

function alphaHex(hex: string, alpha: number): string {
  const c = parseHex(hex);
  if (!c) return hex;
  const a = Math.max(0, Math.min(1, alpha));
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${a})`;
}

// Estado usado apenas na previa web (vite sem Tauri), onde a camada nativa
// nao existe: mantem o painel acessivel como antes.
const WEB_PREVIEW_ONBOARDING: OnboardingState = {
  appVersion: '2.1.0.0',
  termsVersion: '',
  termsAccepted: true,
  onboardingCompleted: true,
  lastSeenVersion: '',
  whatsNewDisabled: false,
  legacyDetected: false,
  legacyPath: '',
  legacyItems: [],
  previewMode: '',
  preview: false,
  dataDir: '',
};

export default function App() {
  const settings = useSettingsBundle();
  const [active, setActive] = useState<SectionId>('overview');
  const [navSeq, setNavSeq] = useState(0);
  const [settingsCategory, setSettingsCategory] = useState<SettingsCategoryId>('general');
  const pageRef = useRef<HTMLElement>(null);
  const [prototypeInfo, setPrototypeInfo] = useState<PrototypeInfo | null>(null);
  const [infoLoaded, setInfoLoaded] = useState(false);
  const [onboarding, setOnboarding] = useState<OnboardingState | null>(null);
  const [onboardingLoaded, setOnboardingLoaded] = useState(false);
  const [deferredMigration, setDeferredMigration] = useState(false);
  const [previewWhatsNewDone, setPreviewWhatsNewDone] = useState(false);
  const [splashContext, setSplashContext] = useState<SplashContext | null>(null);
  const [splashLoaded, setSplashLoaded] = useState(false);
  const [splashDone, setSplashDone] = useState(false);
  const [updateWhatsNewPending, setUpdateWhatsNewPending] = useState(false);
  const [coreStatus, setCoreStatus] = useState<CoreStatusView | null>(null);
  const [coreLoaded, setCoreLoaded] = useState(false);
  const [coreError, setCoreError] = useState<string | null>(null);
  const [providers, setProviders] = useState<ProviderView[] | null>(null);
  const [providersLoaded, setProvidersLoaded] = useState(false);
  const [providersError, setProvidersError] = useState<string | null>(null);
  const [overviewRefreshing, setOverviewRefreshing] = useState(false);
  const [lastUpdated, setLastUpdated] = useState<string>(() => formatClock());
  const [logs, setLogs] = useState<LogsView | null>(null);
  const [logsLoaded, setLogsLoaded] = useState(false);
  const [logsError, setLogsError] = useState<string | null>(null);

  const appTheme = settings.bundle?.appearance.theme === 'light' ? 'light' : 'dark';

  // O tema visual e aplicado no elemento raiz (html[data-theme]); os tokens
  // globais em src/styles/global.css mudam conforme o valor "dark" ou "light".
  // O acento de destaque e aplicado como propriedade inline quando difere do
  // padrao do tema; caso contrario, as propriedades inline sao removidas.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = appTheme;
    const accent = settings.bundle?.appearance?.accentColor;
    const isDefault = accent === DEFAULT_ACCENT;
    if (!isDefault && accent) {
      const base = accent;
      const dark = appTheme === 'dark';
      const lighten = (t: number) => mixWith(base, 255, t);
      const darken = (t: number) => mixWith(base, 0, t);
      const rootStyle = document.documentElement.style;
      rootStyle.setProperty('--accent', base);
      rootStyle.setProperty('--accent-2', lighten(0.15));
      rootStyle.setProperty('--accent-hover', darken(0.15));
      rootStyle.setProperty('--accent-strong', darken(0.25));
      rootStyle.setProperty('--accent-bright', lighten(0.15));
      rootStyle.setProperty('--accent-soft', alphaHex(base, 0.16));
      rootStyle.setProperty('--accent-soft-faint', alphaHex(base, 0.08));
      rootStyle.setProperty('--accent-soft-strong', alphaHex(base, 0.22));
      rootStyle.setProperty('--accent-border', alphaHex(base, 0.42));
      rootStyle.setProperty('--accent-border-strong', alphaHex(base, 0.55));
      rootStyle.setProperty('--accent-ring', alphaHex(base, 0.35));
      rootStyle.setProperty('--accent-glow', alphaHex(base, 0.35));
      rootStyle.setProperty('--accent-grad-a', alphaHex(base, 0.28));
      rootStyle.setProperty('--accent-grad-b', alphaHex(base, 0.08));
      rootStyle.setProperty('--selection-bg', alphaHex(base, 0.30));
      rootStyle.setProperty('--eyebrow', lighten(0.15));
      rootStyle.setProperty('--avatar-bg', alphaHex(base, 0.22));
      rootStyle.setProperty('--chip-bg', alphaHex(base, 0.18));
      rootStyle.setProperty('--chip-text', lighten(0.15));
      rootStyle.setProperty('--accent-text', dark ? lighten(0.45) : darken(0.25));
      rootStyle.setProperty('--accent-text-soft', dark ? lighten(0.60) : darken(0.35));
      rootStyle.setProperty('--accent-text-strong', dark ? lighten(0.75) : darken(0.45));
      rootStyle.setProperty('--accent-icon', dark ? lighten(0.30) : darken(0.10));
    } else {
      document.documentElement.style.removeProperty('--accent');
      document.documentElement.style.removeProperty('--accent-2');
      document.documentElement.style.removeProperty('--accent-hover');
      document.documentElement.style.removeProperty('--accent-strong');
      document.documentElement.style.removeProperty('--accent-bright');
      document.documentElement.style.removeProperty('--accent-soft');
      document.documentElement.style.removeProperty('--accent-soft-faint');
      document.documentElement.style.removeProperty('--accent-soft-strong');
      document.documentElement.style.removeProperty('--accent-border');
      document.documentElement.style.removeProperty('--accent-border-strong');
      document.documentElement.style.removeProperty('--accent-ring');
      document.documentElement.style.removeProperty('--accent-glow');
      document.documentElement.style.removeProperty('--accent-grad-a');
      document.documentElement.style.removeProperty('--accent-grad-b');
      document.documentElement.style.removeProperty('--selection-bg');
      document.documentElement.style.removeProperty('--eyebrow');
      document.documentElement.style.removeProperty('--avatar-bg');
      document.documentElement.style.removeProperty('--chip-bg');
      document.documentElement.style.removeProperty('--chip-text');
      document.documentElement.style.removeProperty('--accent-text');
      document.documentElement.style.removeProperty('--accent-text-soft');
      document.documentElement.style.removeProperty('--accent-text-strong');
      document.documentElement.style.removeProperty('--accent-icon');
    }
  }, [appTheme, settings.bundle?.appearance?.accentColor]);

  const loadLogs = useCallback(async () => {
    const result = await readDiagnostics(20);
    if (result.ok) {
      setLogs(result.data);
      setLogsError(null);
    } else {
      setLogsError(result.error);
    }
    setLogsLoaded(true);
  }, []);

  const loadOverview = useCallback(async (manual = false) => {
    if (manual) setOverviewRefreshing(true);
    const [coreRes, providersRes, logsRes] = await Promise.all([
      getCoreStatus(),
      listProviders(),
      readDiagnostics(20),
    ]);
    if (coreRes.ok) {
      setCoreStatus(coreRes.data);
      setCoreError(null);
    } else {
      setCoreStatus(null);
      setCoreError(coreRes.error);
    }
    setCoreLoaded(true);
    if (providersRes.ok) {
      setProviders(providersRes.data);
      setProvidersError(null);
    } else {
      setProviders(null);
      setProvidersError(providersRes.error);
    }
    setProvidersLoaded(true);
    if (logsRes.ok) {
      setLogs(logsRes.data);
      setLogsError(null);
    } else {
      setLogsError(logsRes.error);
    }
    setLogsLoaded(true);
    setLastUpdated(formatClock());
    if (manual) setOverviewRefreshing(false);
  }, []);

  useEffect(() => {
    if (active === 'overview') void loadOverview();
    else if (active === 'activity') void loadLogs();
  }, [active, loadLogs, loadOverview]);

  const refreshOnboarding = useCallback(async () => {
    const result = await loadOnboardingState();
    if (result.ok) {
      setOnboarding(result.data);
    } else {
      setOnboarding((previous) => previous ?? WEB_PREVIEW_ONBOARDING);
    }
    setOnboardingLoaded(true);
  }, []);

  useEffect(() => {
    void refreshOnboarding();
  }, [refreshOnboarding]);

  // Contexto de arranque: instalacao nova, atualizacao, migracao ou uso normal.
  // Em previa web (sem camada nativa) ou falha na consulta, segue como normal.
  useEffect(() => {
    let alive = true;
    loadSplashContext().then((result) => {
      if (!alive) return;
      if (result.ok) {
        setSplashContext(result.data);
        if (result.data.kind === 'normal' || result.data.skip) {
          setSplashDone(true);
        }
      } else {
        setSplashContext({
          kind: 'normal',
          previousVersion: null,
          migrationPath: null,
          preview: false,
          skip: true,
        });
        setSplashDone(true);
      }
      setSplashLoaded(true);
    });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (updateWhatsNewPending && onboarding?.whatsNewDisabled) {
      setUpdateWhatsNewPending(false);
    }
  }, [updateWhatsNewPending, onboarding]);

  const handleSplashDone = useCallback(() => {
    const needsUpdateNotice =
      splashContext?.kind === 'update' && onboarding?.whatsNewDisabled !== true;
    if (needsUpdateNotice) setUpdateWhatsNewPending(true);
    void (async () => {
      await settings.reload();
      await refreshOnboarding();
      setSplashDone(true);
    })();
  }, [splashContext, onboarding, settings.reload, refreshOnboarding]);

  // Navegacao por paginas: clicar na sidebar troca a secao ativa e cada
  // pagina tem o proprio conteiner rolavel. Nao existe scrollspy nem
  // listener global de rolagem que possa trocar a secao sozinho.
  const navigate = useCallback((section: SectionId) => {
    setActive(section);
    setNavSeq((value) => value + 1);
  }, []);

  useEffect(() => {
    if (active !== 'settings' && pageRef.current) {
      pageRef.current.scrollTop = 0;
    }
  }, [active, navSeq]);

  useEffect(() => {
    let alive = true;
    loadPrototypeInfo().then((info) => {
      if (!alive) return;
      setPrototypeInfo(info);
      setInfoLoaded(true);
    });
    return () => {
      alive = false;
    };
  }, []);

  const appVersion = prototypeInfo?.version ?? FALLBACK_APP_VERSION;
  const nativeLabel = !infoLoaded
    ? 'Verificando…'
    : prototypeInfo
      ? prototypeInfo.architecture
      : 'Prévia web';
  const providerCount = providers?.length ?? 0;
  const enabledCount = providers?.filter((item) => item.enabled).length ?? 0;
  const aliasCount =
    providers?.reduce((total, item) => total + Object.keys(item.modelAliases ?? {}).length, 0) ?? 0;

  // Portao de entrada: carrega preferencias + estado do onboarding antes de
  // decidir entre splash (instalacao nova/atualizacao/migracao), fluxo inicial,
  // re-aceite de termos ou painel principal.
  const loadingLang = settings.bundle?.general.language === 'en' ? 'en' : 'pt-BR';

  const splashRequired =
    splashLoaded &&
    splashContext !== null &&
    !splashContext.skip &&
    splashContext.kind !== 'normal' &&
    !splashDone;

  if (splashRequired && splashContext) {
    return (
      <div data-theme="dark" style={{ display: 'contents' }}>
        <SplashScreen
          key={`${splashContext.kind}-${splashContext.preview ? 'preview' : 'real'}`}
          context={splashContext}
          lang={loadingLang}
          onDone={handleSplashDone}
        />
      </div>
    );
  }

  // Enquanto as preferencias e o estado do onboarding carregam, a interface
  // React aparece naturalmente, sem tela minima de carregamento duplicada.
  if (!settings.bundle || !onboardingLoaded || !onboarding) {
    return null;
  }

  let onboardingStage: OnboardingStage | null = null;
  let onboardingIsMigration = false;
  if (!onboarding.onboardingCompleted) {
    if (onboarding.preview && onboarding.previewMode === 'whatsnew') {
      if (!previewWhatsNewDone) onboardingStage = 'whatsnew-preview';
    } else if (onboarding.termsAccepted) {
      // Retomada depois de fechar no meio: os termos ja aceitos nao sao
      // pedidos de novo; segue direto para a personalizacao.
      onboardingStage = 'personalization';
      onboardingIsMigration = onboarding.legacyDetected;
    } else if (onboarding.legacyDetected && !deferredMigration) {
      onboardingStage = 'migration';
      onboardingIsMigration = true;
    } else if (!onboarding.legacyDetected) {
      onboardingStage = 'welcome';
    }
  } else if (!onboarding.termsAccepted) {
    onboardingStage = 'terms-reaccept';
  } else if (updateWhatsNewPending && !onboarding.whatsNewDisabled) {
    // Atualizacao detectada no splash: as novidades aparecem uma vez nesta
    // sessao (o splash ja gravou lastSeenVersion), salvo se o usuario desmarcou.
    onboardingStage = 'whatsnew-update';
  }

  if (onboardingStage) {
    return (
      <div data-theme="dark" style={{ display: 'contents' }}>
        <OnboardingFlow
          key={`${onboardingStage}-${onboarding.previewMode}`}
          bundle={settings.bundle}
          onboarding={onboarding}
          initialStage={onboardingStage}
          isMigration={onboardingIsMigration}
          updateGeneral={settings.updateGeneral}
          reload={settings.reload}
          onFinished={() => {
            if (onboarding.preview && onboarding.previewMode === 'whatsnew') {
              setPreviewWhatsNewDone(true);
            }
            if (onboardingStage === 'whatsnew-update') {
              setUpdateWhatsNewPending(false);
            }
            void refreshOnboarding();
          }}
          onDeferMigration={() => setDeferredMigration(true)}
        />
      </div>
    );
  }

  return (
    <div className={styles.app}>
      <Sidebar
        activeSection={active}
        version={appVersion}
        lang={settings.bundle?.general.language === 'en' ? 'en' : 'pt-BR'}
        onNavigate={navigate}
      />

      <div className={styles.main}>
        {active === 'settings' ? (
          <main id="app-main" className={styles.settingsStage}>
            <SettingsView
              settings={settings}
              category={settingsCategory}
              onCategoryChange={setSettingsCategory}
              onNavigate={navigate}
              scrollResetSignal={navSeq}
            />
          </main>
        ) : (
          <main id="app-main" ref={pageRef} key={active} className={styles.page}>
            <div className={styles.content}>
              {active === 'overview' ? (
                <div id="overview" className={styles.section}>
                  <Topbar />

                  <div className={styles.overviewBar}>
                    <span className={styles.updated}>Atualizado às {lastUpdated}</span>
                    <button
                      type="button"
                      className={styles.refreshButton}
                      onClick={() => void loadOverview(true)}
                      disabled={overviewRefreshing}
                    >
                      <RefreshCw
                        size={15}
                        strokeWidth={2}
                        aria-hidden="true"
                        className={overviewRefreshing ? styles.spin : undefined}
                      />
                      {overviewRefreshing ? 'Atualizando…' : 'Atualizar'}
                    </button>
                  </div>

                  <CoreCard
                    status={coreStatus}
                    loading={!coreLoaded}
                    error={coreError}
                    version={appVersion}
                    nativeLabel={nativeLabel}
                    onOpenRouting={() => {
                      setSettingsCategory('routing');
                      navigate('settings');
                    }}
                  />

                  <div className={styles.statsGrid}>
                    <StatCard
                      icon={Server}
                      label="Provedores cadastrados"
                      value={!providersLoaded ? '…' : providers ? providerCount : '—'}
                      hint="Total no catálogo"
                    />
                    <StatCard
                      icon={Plug}
                      label="Provedores habilitados"
                      value={!providersLoaded ? '…' : providers ? enabledCount : '—'}
                      hint="Disponíveis para o roteamento"
                    />
                    <StatCard
                      icon={Layers}
                      label="Aliases de modelo"
                      value={!providersLoaded ? '…' : providers ? aliasCount : '—'}
                      hint="Apelidos configurados"
                    />
                  </div>

                  {providersError ? (
                    <p className={styles.sectionHint} role="status">
                      Não foi possível carregar os provedores: {providersError}
                    </p>
                  ) : providersLoaded && providers && providerCount === 0 ? (
                    <p className={styles.sectionHint} role="status">
                      Nenhum provedor cadastrado ainda. Configure em Provedores.
                      <button
                        type="button"
                        className={styles.inlineLink}
                        onClick={() => navigate('providers')}
                      >
                        Ir para Provedores
                      </button>
                    </p>
                  ) : null}

                  <ActivityFeed
                    domId="overview-activity"
                    logs={logs}
                    loaded={logsLoaded}
                    error={logsError}
                    limit={5}
                    onRetry={() => void loadOverview(true)}
                    onOpenDiagnostics={() => {
                      setSettingsCategory('diagnostics');
                      navigate('settings');
                    }}
                    onOpenActivity={() => navigate('activity')}
                  />
                </div>
              ) : null}

              {active === 'clients' ? (
                <div id="clients" className={styles.section}>
                  <ConnectedApps />
                </div>
              ) : null}

              {active === 'providers' ? (
                <div id="providers" className={styles.section}>
                  <ProviderTable />
                </div>
              ) : null}

              {active === 'activity' ? (
                <div id="activity" className={styles.section}>
                  <ActivityFeed
                    logs={logs}
                    loaded={logsLoaded}
                    error={logsError}
                    onRetry={() => void loadLogs()}
                    onOpenDiagnostics={() => {
                      setSettingsCategory('diagnostics');
                      navigate('settings');
                    }}
                  />
                </div>
              ) : null}
            </div>
          </main>
        )}

        <footer className={styles.pageFooter}>
          <span>ZENTRA Control Center • {appVersion}</span>
          <span className={styles.footerLinks}>
            <button
              type="button"
              className={styles.footerLink}
              onClick={() => void openExternalLink('github')}
            >
              GitHub
            </button>
            <span aria-hidden="true">·</span>
            <button
              type="button"
              className={styles.footerLink}
              onClick={() => void openExternalLink('youtube')}
            >
              YouTube
            </button>
            <span aria-hidden="true">·</span>
            <button
              type="button"
              className={styles.footerLink}
              onClick={() => void openExternalLink('discord')}
            >
              Discord
            </button>
          </span>
        </footer>
      </div>
    </div>
  );
}
