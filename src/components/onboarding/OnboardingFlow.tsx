import { useCallback, useEffect, useState } from 'react';
import {
  ArrowRight,
  Check,
  CircleAlert,
  CircleCheck,
  FileText,
  FolderOpen,
  History,
  LoaderCircle,
  Monitor,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import type {
  GeneralSettings,
  Language,
  LegalDocument,
  OnboardingState,
  SettingsBundle,
} from '../../types';
import {
  applyOnboarding,
  dismissWhatsNew,
  exitApp,
  loadLegalDocument,
  pickDataFolder,
} from '../../lib/prototypeBridge';
import { WhatsNewHistory } from './WhatsNewHistory';
import styles from './Onboarding.module.css';

export type OnboardingStage =
  | 'welcome'
  | 'migration'
  | 'terms'
  | 'terms-reaccept'
  | 'personalization'
  | 'whatsnew-migration'
  | 'whatsnew-update'
  | 'whatsnew-preview';

interface OnboardingFlowProps {
  bundle: SettingsBundle;
  onboarding: OnboardingState;
  initialStage: OnboardingStage;
  isMigration: boolean;
  updateGeneral: (patch: Partial<GeneralSettings>) => Promise<boolean>;
  reload: () => Promise<boolean>;
  onFinished: () => void;
  onDeferMigration: () => void;
}

const STEP_LABELS: Record<string, { pt: string; en: string }> = {
  welcome: { pt: 'Boas-vindas', en: 'Welcome' },
  migration: { pt: 'Aviso', en: 'Notice' },
  terms: { pt: 'Termos', en: 'Terms' },
  personalization: { pt: 'Personalização', en: 'Personalization' },
  whatsnew: { pt: 'Novidades', en: 'What’s New' },
};

function Spinner({ size = 15 }: { size?: number }) {
  return <LoaderCircle size={size} strokeWidth={2} className={styles.spin} aria-hidden="true" />;
}

export function OnboardingFlow({
  bundle,
  onboarding,
  initialStage,
  isMigration,
  updateGeneral,
  reload,
  onFinished,
  onDeferMigration,
}: OnboardingFlowProps) {
  const [stage, setStage] = useState<OnboardingStage>(initialStage);
  const [lang, setLang] = useState<Language>(() =>
    bundle.general.language === 'en' ? 'en' : 'pt-BR',
  );
  const tr = useCallback((pt: string, en: string) => (lang === 'en' ? en : pt), [lang]);

  // Termos
  const [termsDoc, setTermsDoc] = useState<LegalDocument | null>(null);
  const [termsLoading, setTermsLoading] = useState(false);
  const [termsError, setTermsError] = useState<string | null>(null);
  const [termsNonce, setTermsNonce] = useState(0);
  const [accepted, setAccepted] = useState(false);
  const [termsSaving, setTermsSaving] = useState(false);
  const [termsSaveError, setTermsSaveError] = useState<string | null>(null);

  // Personalizacao
  const [pendingFolder, setPendingFolder] = useState<string | null>(null);
  const [pickingFolder, setPickingFolder] = useState(false);
  const [folderError, setFolderError] = useState<string | null>(null);
  const [startupWithWindows, setStartupWithWindows] = useState(false);
  const [applying, setApplying] = useState(false);
  const [applyError, setApplyError] = useState<string | null>(null);

  // Novidades
  const [whatsNewDisabled, setWhatsNewDisabled] = useState(false);
  const [whatsSaving, setWhatsSaving] = useState(false);
  const [whatsError, setWhatsError] = useState<string | null>(null);

  const [exitError, setExitError] = useState<string | null>(null);

  const currentFolder = bundle.storage.root;
  const effectiveFolder = pendingFolder ?? currentFolder;
  const hasPendingFolder = Boolean(pendingFolder && pendingFolder !== currentFolder);

  useEffect(() => {
    if (stage !== 'terms' && stage !== 'terms-reaccept') return;
    let alive = true;
    setTermsLoading(true);
    setTermsError(null);
    loadLegalDocument('terms', lang).then((result) => {
      if (!alive) return;
      setTermsLoading(false);
      if (result.ok) {
        setTermsDoc(result.data);
      } else {
        setTermsDoc(null);
        setTermsError(result.error);
      }
    });
    return () => {
      alive = false;
    };
  }, [stage, lang, termsNonce]);

  const handleExit = async () => {
    setExitError(null);
    const result = await exitApp();
    if (!result.ok) {
      setExitError(result.error);
    }
  };

  const handleAcceptTerms = async () => {
    if (!accepted || termsSaving) return;
    setTermsSaveError(null);
    setTermsSaving(true);
    const ok = await updateGeneral({
      termsAcceptedVersion: onboarding.termsVersion,
      language: lang,
    });
    setTermsSaving(false);
    if (!ok) {
      setTermsSaveError(
        tr(
          'Não foi possível gravar o aceite dos termos. Verifique a pasta de dados e tente novamente.',
          'Could not save the terms acceptance. Check the data folder and try again.',
        ),
      );
      return;
    }
    if (stage === 'terms-reaccept') {
      onFinished();
      return;
    }
    setStage('personalization');
  };

  const chooseFolder = async () => {
    if (pickingFolder) return;
    setFolderError(null);
    setPickingFolder(true);
    const result = await pickDataFolder(effectiveFolder);
    setPickingFolder(false);
    if (!result.ok) {
      setFolderError(result.error);
      return;
    }
    if (result.data) {
      setPendingFolder(result.data);
    }
  };

  const handleApply = async () => {
    if (applying) return;
    setApplyError(null);
    setApplying(true);
    const base = bundle;
    const nextGeneral: GeneralSettings = {
      ...base.general,
      language: lang,
      closeBehavior: 'exit',
      onboardingCompleted: true,
      termsAcceptedVersion: onboarding.termsVersion,
    };
    const changedFolder = hasPendingFolder ? pendingFolder : null;
    const result = await applyOnboarding({
      general: nextGeneral,
      appearance: base.appearance,
      dataDir: changedFolder,
      startupWithWindows,
    });
    if (!result.ok) {
      setApplying(false);
      setApplyError(result.error);
      return;
    }
    await reload();
    setApplying(false);
    const showWhatsNew =
      isMigration &&
      !nextGeneral.whatsNewDisabled &&
      nextGeneral.lastSeenVersion !== onboarding.appVersion;
    if (showWhatsNew) {
      setStage('whatsnew-migration');
    } else {
      onFinished();
    }
  };

  const handleCloseWhatsNew = async () => {
    if (whatsSaving) return;
    setWhatsError(null);
    setWhatsSaving(true);
    const result = await dismissWhatsNew(whatsNewDisabled);
    if (!result.ok) {
      setWhatsSaving(false);
      setWhatsError(result.error);
      return;
    }
    await reload();
    setWhatsSaving(false);
    onFinished();
  };

  const stepKeys =
    stage === 'terms-reaccept'
      ? ['terms']
      : stage === 'whatsnew-preview' || stage === 'whatsnew-update'
        ? ['whatsnew']
        : isMigration
          ? ['migration', 'terms', 'personalization', 'whatsnew']
          : ['welcome', 'terms', 'personalization'];
  const currentKey =
    stage === 'welcome'
      ? 'welcome'
      : stage === 'migration'
        ? 'migration'
        : stage === 'personalization'
          ? 'personalization'
          : stage === 'terms' || stage === 'terms-reaccept'
            ? 'terms'
            : 'whatsnew';
  const currentIndex = stepKeys.indexOf(currentKey);

  const termsAria = tr('Termos de utilização', 'Terms of use');

  return (
    <div className={styles.shell}>
      <header className={styles.topbar}>
        <div className={styles.brand}>
          <span className={styles.brandMark}>
            <Sparkles size={18} strokeWidth={1.9} aria-hidden="true" />
          </span>
          <div className={styles.brandText}>
            <strong>ZENTRA Control Center</strong>
            <small>
              {onboarding.appVersion} •{' '}
              {stage === 'whatsnew-update'
                ? tr('Atualização', 'Update')
                : tr('Configuração inicial', 'Initial setup')}
            </small>
          </div>
        </div>

        <div
          className={styles.langSwitch}
          role="group"
          aria-label={tr('Idioma da interface', 'Interface language')}
        >
          <button
            type="button"
            className={lang === 'pt-BR' ? styles.langActive : styles.langButton}
            aria-pressed={lang === 'pt-BR'}
            onClick={() => setLang('pt-BR')}
          >
            PT-BR
          </button>
          <button
            type="button"
            className={lang === 'en' ? styles.langActive : styles.langButton}
            aria-pressed={lang === 'en'}
            onClick={() => setLang('en')}
          >
            EN
          </button>
        </div>
      </header>

      <nav className={styles.steps} aria-label={tr('Etapas da configuração', 'Setup steps')}>
        {stepKeys.map((key, index) => {
          const label = STEP_LABELS[key];
          const done = index < currentIndex;
          const active = index === currentIndex;
          return (
            <span
              key={key}
              className={`${styles.step} ${active ? styles.stepActive : ''} ${done ? styles.stepDone : ''}`}
              aria-current={active ? 'step' : undefined}
            >
              <span className={styles.stepNum}>
                {done ? <Check size={11} strokeWidth={2.5} aria-hidden="true" /> : index + 1}
              </span>
              {lang === 'en' ? label.en : label.pt}
            </span>
          );
        })}
      </nav>

      <main className={styles.stage}>
        {stage === 'welcome' ? (
          <section className={styles.card}>
            <div className={styles.hero}>
              <span className={styles.heroIcon}>
                <Sparkles size={24} strokeWidth={1.8} aria-hidden="true" />
              </span>
              <div>
                <span className={styles.eyebrow}>
                  {tr('Primeiro acesso', 'First run')}
                </span>
                <h1>{tr('Bem-vindo ao ZENTRA Control Center 2.0', 'Welcome to ZENTRA Control Center 2.0')}</h1>
                <p>
                  {tr(
                    'Vamos configurar o essencial em poucos passos: termos de uso, pasta de dados, idioma e início com o Windows. Nenhum provedor ou chave é solicitado aqui.',
                    'Let’s set up the essentials in a few steps: terms of use, data folder, language and Windows startup. No provider or key is requested here.',
                  )}
                </p>
              </div>
            </div>

            <div className={styles.featureGrid}>
              <div className={styles.featureCard}>
                <FileText size={18} strokeWidth={1.9} aria-hidden="true" />
                <strong>{tr('Termos de uso 2.0', 'Terms of Use 2.0')}</strong>
                <p>
                  {tr(
                    'Leia e aceite os termos licenciados em PolyForm Noncommercial 1.0.0. A recusa encerra o aplicativo.',
                    'Read and accept the terms licensed under PolyForm Noncommercial 1.0.0. Declining closes the application.',
                  )}
                </p>
              </div>
              <div className={styles.featureCard}>
                <Monitor size={18} strokeWidth={1.9} aria-hidden="true" />
                <strong>{tr('Personalização', 'Personalization')}</strong>
                <p>
                  {tr(
                    'Escolha a pasta de dados, o idioma, iniciar com o Windows e o comportamento ao fechar.',
                    'Choose the data folder, language, Windows startup and close behavior.',
                  )}
                </p>
              </div>
              <div className={styles.featureCard}>
                <ShieldCheck size={18} strokeWidth={1.9} aria-hidden="true" />
                <strong>{tr('Pronto para usar', 'Ready to use')}</strong>
                <p>
                  {tr(
                    'Ao concluir, o ZENTRA abre no painel principal. Tudo pode ser alterado depois em Configurações.',
                    'When you finish, ZENTRA opens on the main dashboard. Everything can be changed later in Settings.',
                  )}
                </p>
              </div>
            </div>

            <p className={styles.smallNote}>
              {tr(
                'Sem telemetria: suas preferências ficam no computador, na pasta de dados escolhida.',
                'No telemetry: your preferences stay on your computer, in the chosen data folder.',
              )}
            </p>

            <div className={styles.cardFooter}>
              <button type="button" className={styles.secondaryButton} onClick={() => void handleExit()}>
                {tr('Sair', 'Exit')}
              </button>
              <button type="button" className={styles.primaryButton} onClick={() => setStage('terms')}>
                {tr('Começar', 'Get started')}
                <ArrowRight size={15} strokeWidth={2} aria-hidden="true" />
              </button>
            </div>
          </section>
        ) : null}

        {stage === 'migration' ? (
          <section className={styles.card}>
            <div className={styles.hero}>
              <span className={styles.heroIcon}>
                <History size={24} strokeWidth={1.8} aria-hidden="true" />
              </span>
              <div>
                <span className={styles.eyebrow}>
                  {tr('Migração detectada', 'Migration detected')}
                </span>
                <h1>{tr('O ZENTRA evoluiu', 'ZENTRA has evolved')}</h1>
                <p>
                  {tr(
                    'Encontramos dados da versão anterior neste computador. Nada na pasta antiga foi alterado ou apagado.',
                    'We found data from the previous version on this computer. Nothing in the old folder was changed or deleted.',
                  )}
                </p>
              </div>
            </div>

            <div className={styles.legacyBox}>
              <span className={styles.label}>{tr('Pasta da versão anterior', 'Previous version folder')}</span>
              <code className={styles.pathCode}>{onboarding.legacyPath || '—'}</code>
              {onboarding.legacyItems.length > 0 ? (
                <div className={styles.chips}>
                  {onboarding.legacyItems.map((item) => (
                    <span key={item} className={styles.chip}>{item}</span>
                  ))}
                </div>
              ) : null}
            </div>

            <div className={styles.infoBox}>
              <CircleCheck size={16} strokeWidth={2} aria-hidden="true" />
              <span>
                {tr(
                  'O ZENTRA 2.0 usa uma pasta de dados própria. Nesta versão, a migração prepara a transição e mantém os dados antigos intactos; a importação automática de provedores será ativada quando o Core estiver integrado.',
                  'ZENTRA 2.0 uses its own data folder. In this version, migration prepares the transition and keeps old data intact; automatic provider import will be enabled once the Core is integrated.',
                )}
              </span>
            </div>

            <p className={styles.smallNote}>
              {tr(
                '“Migrar depois” abre o ZENTRA sem concluir a configuração e o aviso será exibido novamente no próximo arranque. Os dados antigos permanecem preservados.',
                '“Migrate later” opens ZENTRA without finishing setup and the notice will be shown again on the next launch. Old data remains preserved.',
              )}
            </p>

            <div className={styles.cardFooter}>
              <button
                type="button"
                className={styles.secondaryButton}
                onClick={onDeferMigration}
              >
                {tr('Migrar depois', 'Migrate later')}
              </button>
              <button
                type="button"
                className={styles.primaryButton}
                onClick={() => setStage('terms')}
              >
                {tr('Migrar agora', 'Migrate now')}
                <ArrowRight size={15} strokeWidth={2} aria-hidden="true" />
              </button>
            </div>
          </section>
        ) : null}

        {stage === 'terms' || stage === 'terms-reaccept' ? (
          <section className={styles.card}>
            <div className={styles.cardHead}>
              <div>
                <span className={styles.eyebrow}>
                  {stage === 'terms-reaccept'
                    ? tr('Aceite necessário', 'Acceptance required')
                    : tr('Termos de uso', 'Terms of Use')}
                </span>
                <h1>
                  {stage === 'terms-reaccept'
                    ? tr('Termos de Utilização 2.0 atualizados', 'Terms of Use 2.0 updated')
                    : tr('Termos de Utilização 2.0', 'Terms of Use 2.0')}
                </h1>
                <p>
                  {stage === 'terms-reaccept'
                    ? tr(
                        'A versão dos termos mudou. Aceite novamente para continuar usando o ZENTRA.',
                        'The terms version has changed. Accept again to keep using ZENTRA.',
                      )
                    : tr(
                        'Leia os termos com atenção. O aceite é obrigatório para continuar; a recusa encerra o aplicativo.',
                        'Read the terms carefully. Acceptance is mandatory to continue; declining closes the application.',
                      )}
                </p>
                <p className={styles.metaLine}>
                  {tr('Versão dos termos:', 'Terms version:')} <code>{onboarding.termsVersion}</code>
                  {termsDoc ? (
                    <>
                      {' '}• {tr('Atualizado em', 'Updated on')} {termsDoc.updatedAt}
                    </>
                  ) : null}
                </p>
              </div>
            </div>

            <div className={styles.bodyFill}>
              {termsLoading ? (
                <div className={styles.loadingBox}>
                  <Spinner size={18} />
                  <span>{tr('Carregando termos…', 'Loading terms…')}</span>
                </div>
              ) : termsError ? (
                <div className={styles.errorBox} role="alert">
                  <CircleAlert size={16} strokeWidth={2} aria-hidden="true" />
                  <span>{termsError}</span>
                  <button
                    type="button"
                    className={styles.linkButton}
                    onClick={() => setTermsNonce((value) => value + 1)}
                  >
                    {tr('Tentar novamente', 'Try again')}
                  </button>
                </div>
              ) : (
                <div
                  className={styles.docBox}
                  tabIndex={0}
                  role="region"
                  aria-label={termsAria}
                >
                  <pre className={styles.docText}>{termsDoc?.content}</pre>
                </div>
              )}

              <label className={styles.acceptCheck}>
                <input
                  type="checkbox"
                  checked={accepted}
                  disabled={termsSaving || termsLoading || Boolean(termsError) || !termsDoc}
                  onChange={(event) => setAccepted(event.target.checked)}
                />
                <span>
                  {tr(
                    'Li e aceito os Termos de Utilização 2.0.',
                    'I have read and accept the Terms of Use 2.0.',
                  )}
                </span>
              </label>
              {termsSaveError ? (
                <p className={styles.inlineError} role="alert">
                  <CircleAlert size={14} strokeWidth={2} aria-hidden="true" />
                  <span>{termsSaveError}</span>
                </p>
              ) : null}
            </div>

            <div className={styles.cardFooter}>
              <button
                type="button"
                className={styles.secondaryButton}
                onClick={() => void handleExit()}
                disabled={termsSaving}
              >
                {tr('Recusar e sair', 'Decline and exit')}
              </button>
              <button
                type="button"
                className={styles.primaryButton}
                onClick={() => void handleAcceptTerms()}
                disabled={
                  !accepted || termsSaving || termsLoading || Boolean(termsError) || !termsDoc
                }
              >
                {termsSaving ? (
                  <>
                    <Spinner />
                    {tr('Salvando…', 'Saving…')}
                  </>
                ) : (
                  <>
                    {tr('Aceitar e continuar', 'Accept and continue')}
                    <ArrowRight size={15} strokeWidth={2} aria-hidden="true" />
                  </>
                )}
              </button>
            </div>
          </section>
        ) : null}

        {stage === 'personalization' ? (
          <section className={styles.card}>
            <div className={styles.cardHead}>
              <div>
                <span className={styles.eyebrow}>{tr('Personalização', 'Personalization')}</span>
                <h1>{tr('Personalize o ZENTRA', 'Personalize ZENTRA')}</h1>
                <p>
                  {tr(
                    'Escolha o essencial agora. Provedores e chaves não são configurados nesta etapa e podem ser ajustados depois em Configurações.',
                    'Choose the essentials now. Providers and keys are not configured in this step and can be adjusted later in Settings.',
                  )}
                </p>
              </div>
            </div>

            <div className={styles.body}>
              <div className={styles.settingBlock}>
                <div className={styles.settingHead}>
                  <strong>{tr('Pasta de dados', 'Data folder')}</strong>
                  <p>
                    {tr(
                      'Onde ficam preferências, backups e diagnósticos. A pasta é criada ou validada ao confirmar.',
                      'Where preferences, backups and diagnostics are stored. The folder is created or checked on confirm.',
                    )}
                  </p>
                </div>
                <div className={styles.pathRow}>
                  <code className={styles.pathValue}>{effectiveFolder}</code>
                  <div className={styles.pathButtons}>
                    {hasPendingFolder ? (
                      <button
                        type="button"
                        className={styles.ghostButton}
                        onClick={() => {
                          setPendingFolder(null);
                          setFolderError(null);
                        }}
                        disabled={pickingFolder || applying}
                      >
                        {tr('Usar pasta atual', 'Use current folder')}
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className={styles.secondaryButton}
                      onClick={() => void chooseFolder()}
                      disabled={pickingFolder || applying}
                    >
                      {pickingFolder ? <Spinner /> : <FolderOpen size={14} strokeWidth={2} aria-hidden="true" />}
                      {pickingFolder
                        ? tr('Abrindo seletor…', 'Opening picker…')
                        : tr('Escolher outra pasta', 'Choose another folder')}
                    </button>
                  </div>
                </div>
                {hasPendingFolder ? (
                  <p className={styles.pendingNote}>
                    <CircleCheck size={14} strokeWidth={2} aria-hidden="true" />
                    <span>
                      {tr(
                        'Nova pasta será aplicada ao confirmar.',
                        'New folder will be applied when you confirm.',
                      )}
                    </span>
                  </p>
                ) : null}
                {folderError ? (
                  <p className={styles.inlineError} role="alert">
                    <CircleAlert size={14} strokeWidth={2} aria-hidden="true" />
                    <span>{folderError}</span>
                  </p>
                ) : null}
              </div>

              <div className={styles.settingBlock}>
                <div className={styles.settingRow}>
                  <div>
                    <strong>{tr('Idioma da interface', 'Interface language')}</strong>
                    <p>
                      {tr(
                        'Aplicado ao ZENTRA e às Configurações.',
                        'Applied to ZENTRA and Settings.',
                      )}
                    </p>
                  </div>
                  <select
                    className={styles.select}
                    aria-label={tr('Idioma da interface', 'Interface language')}
                    value={lang}
                    disabled={applying}
                    onChange={(event) => setLang(event.target.value === 'en' ? 'en' : 'pt-BR')}
                  >
                    <option value="pt-BR">Português (Brasil)</option>
                    <option value="en">English</option>
                  </select>
                </div>
              </div>

              <div className={styles.settingBlock}>
                <div className={styles.settingRow}>
                  <div>
                    <strong>{tr('Iniciar com o Windows', 'Start with Windows')}</strong>
                    <p>
                      {tr(
                        'Registra a interface para abrir com o Windows. Desligado por padrão.',
                        'Registers the interface to start with Windows. Off by default.',
                      )}
                    </p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={startupWithWindows}
                    aria-label={tr('Iniciar com o Windows', 'Start with Windows')}
                    className={`${styles.toggle} ${startupWithWindows ? styles.toggleOn : ''}`}
                    disabled={!bundle.startup.supported || applying}
                    onClick={() => setStartupWithWindows((value) => !value)}
                  >
                    <span className={styles.toggleKnob} />
                  </button>
                </div>
                {!bundle.startup.supported ? (
                  <p className={styles.smallNote}>{bundle.startup.detail}</p>
                ) : null}
              </div>

              <div className={styles.settingBlock}>
                <div className={styles.settingHead}>
                  <strong>{tr('Ao fechar o aplicativo', 'When closing the application')}</strong>
                  <p>
                    {tr(
                      'Apenas o comportamento disponível pode ser escolhido.',
                      'Only the available behavior can be chosen.',
                    )}
                  </p>
                </div>
                <div className={styles.choiceRow}>
                  <button
                    type="button"
                    className={`${styles.choiceCard} ${styles.choiceCardActive}`}
                    aria-pressed="true"
                  >
                    <X size={17} strokeWidth={1.9} aria-hidden="true" />
                    <span className={styles.choiceText}>
                      <strong>{tr('Fechar o aplicativo', 'Close the application')}</strong>
                      <small>
                        {tr(
                          'Fechar a janela encerra o ZENTRA Control Center.',
                          'Closing the window exits ZENTRA Control Center.',
                        )}
                      </small>
                    </span>
                    <span className={styles.choicePill}>{tr('Ativo', 'Active')}</span>
                  </button>
                </div>
                <p className={styles.smallNote}>
                  {tr(
                    '“Minimizar para a bandeja” não está disponível nesta versão: a bandeja do sistema (tray) ainda não foi implementada. A opção será exibida quando existir.',
                    '“Minimize to tray” is not available in this version: the system tray is not implemented yet. The option will be shown once it exists.',
                  )}
                </p>
              </div>

              {applyError ? (
                <div className={styles.errorBox} role="alert">
                  <CircleAlert size={16} strokeWidth={2} aria-hidden="true" />
                  <span>{applyError}</span>
                </div>
              ) : null}
            </div>

            <div className={styles.cardFooter}>
              <button
                type="button"
                className={styles.secondaryButton}
                onClick={() => void handleExit()}
                disabled={applying}
              >
                {tr('Sair', 'Exit')}
              </button>
              <button
                type="button"
                className={styles.primaryButton}
                onClick={() => void handleApply()}
                disabled={applying || pickingFolder}
              >
                {applying ? (
                  <>
                    <Spinner />
                    {tr('Aplicando…', 'Applying…')}
                  </>
                ) : (
                  <>
                    {isMigration
                      ? tr('Continuar', 'Continue')
                      : tr('Concluir e abrir o ZENTRA', 'Finish and open ZENTRA')}
                    <ArrowRight size={15} strokeWidth={2} aria-hidden="true" />
                  </>
                )}
              </button>
            </div>
          </section>
        ) : null}

        {stage === 'whatsnew-migration' ||
        stage === 'whatsnew-preview' ||
        stage === 'whatsnew-update' ? (
          <section className={styles.card}>
            <div className={styles.cardHead}>
              <div>
                <span className={styles.eyebrow}>{tr('Novidades', 'What’s New')}</span>
                <h1>
                  {tr(
                    `Novidades da versão ${onboarding.appVersion}`,
                    `What’s New in version ${onboarding.appVersion}`,
                  )}
                </h1>
                <p>
                  {tr(
                    'Resumo das mudanças desta versão e histórico recente.',
                    'Summary of this version’s changes and recent history.',
                  )}
                </p>
              </div>
            </div>

            <div className={styles.body}>
              <WhatsNewHistory lang={lang} />
            </div>

            {whatsError ? (
              <div className={styles.errorBox} role="alert">
                <CircleAlert size={16} strokeWidth={2} aria-hidden="true" />
                <span>{whatsError}</span>
              </div>
            ) : null}

            <div className={styles.cardFooter}>
              <label className={styles.acceptCheck}>
                <input
                  type="checkbox"
                  checked={whatsNewDisabled}
                  disabled={whatsSaving}
                  onChange={(event) => setWhatsNewDisabled(event.target.checked)}
                />
                <span>
                  {tr(
                    'Não mostrar novidades automaticamente nas próximas versões',
                    'Do not show What’s New automatically in future versions',
                  )}
                </span>
              </label>
              <button
                type="button"
                className={styles.primaryButton}
                onClick={() => void handleCloseWhatsNew()}
                disabled={whatsSaving}
              >
                {whatsSaving ? (
                  <>
                    <Spinner />
                    {tr('Salvando…', 'Saving…')}
                  </>
                ) : (
                  tr('Fechar', 'Close')
                )}
              </button>
            </div>
          </section>
        ) : null}
      </main>

      {exitError ? (
        <div className={styles.exitError} role="alert">
          <CircleAlert size={15} strokeWidth={2} aria-hidden="true" />
          <span>{exitError}</span>
        </div>
      ) : null}
    </div>
  );
}
