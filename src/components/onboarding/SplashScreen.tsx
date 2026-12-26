import { useEffect, useRef, useState } from 'react';
import type { Language, SplashContext, SplashKind } from '../../types';
import { loadSettingsBundle, saveSettings, runSplashStep } from '../../lib/prototypeBridge';
import styles from './SplashScreen.module.css';

type SplashContentKind = Exclude<SplashKind, 'normal'>;

interface StepDef {
  id: string;
  pt: string;
  en: string;
}

interface StepState {
  id: string;
  status: 'pending' | 'running' | 'done' | 'failed';
  message: string;
}

const STEPS: Record<SplashContentKind, StepDef[]> = {
  new: [
    { id: 'prepare_environment', pt: 'Preparando seu ambiente', en: 'Preparing your environment' },
    { id: 'verify_components', pt: 'Verificando componentes', en: 'Checking components' },
    { id: 'load_interface', pt: 'Carregando interface', en: 'Loading interface' },
  ],
  update: [
    {
      id: 'check_previous_version',
      pt: 'Verificando a versão anterior',
      en: 'Checking the previous version',
    },
    {
      id: 'prepare_components',
      pt: 'Preparando seus componentes',
      en: 'Preparing your components',
    },
    {
      id: 'apply_updates',
      pt: 'Finalizando a atualização',
      en: 'Finishing the update',
    },
  ],
  migration: [
    {
      id: 'verify_previous_install',
      pt: 'Verificando informações existentes',
      en: 'Checking existing information',
    },
    {
      id: 'prepare_components',
      pt: 'Preparando seu ambiente',
      en: 'Preparing your environment',
    },
    {
      id: 'prepare_migration',
      pt: 'Protegendo seus dados',
      en: 'Protecting your data',
    },
  ],
};

interface SplashScreenProps {
  context: SplashContext;
  lang: Language;
  onDone: () => void;
}

type CopyKey = 'welcome' | 'lead' | 'caption' | 'start' | 'retry';

const OPENING_COPY: Record<'pt-BR' | 'en', Record<CopyKey, string>> = {
  'pt-BR': {
    welcome: 'Bem-vindo ao ZENTRA',
    lead: 'Uma nova experiência começa aqui.',
    caption: 'Seu ambiente está pronto para iniciar.',
    start: 'Iniciar →',
    retry: 'Tentar novamente',
  },
  en: {
    welcome: 'Welcome to ZENTRA',
    lead: 'A new experience begins here.',
    caption: 'Your environment is ready to get started.',
    start: 'Get started →',
    retry: 'Try again',
  },
};

const GENERIC_FAILURE = {
  'pt-BR': 'Não foi possível concluir esta etapa da preparação. Tente novamente.',
  en: 'Could not complete this preparation step. Try again.',
};

const CRITICAL_FAILURE = {
  'pt-BR': 'Não foi possível concluir a preparação do ZENTRA. Nenhuma alteração crítica foi aplicada. Feche o aplicativo e tente novamente.',
  en: 'Could not finish preparing ZENTRA. No critical change was applied. Close the application and try again.',
};

export function SplashScreen({ context, lang: initialLang, onDone }: SplashScreenProps) {
  const kind: SplashContentKind = context.kind === 'normal' ? 'new' : context.kind;
  const definitions = STEPS[kind];

  const [currentLang, setCurrentLang] = useState<Language>(initialLang);
  const [isRunning, setIsRunning] = useState(false);
  const [, setSteps] = useState<StepState[]>(() =>
    definitions.map((definition) => ({
      id: definition.id,
      status: 'pending' as const,
      message: '',
    })),
  );
  const [failedIndex, setFailedIndex] = useState<number | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const mountedRef = useRef(false);

  const handleLanguageChange = (next: Language) => {
    setCurrentLang(next);
  };

  const copyLang = (pt: string, en: string) => (currentLang === 'en' ? en : pt);

  const currentCopy = (key: CopyKey) =>
    currentLang === 'en' ? OPENING_COPY.en[key] : OPENING_COPY['pt-BR'][key];

  const persistLanguage = async (): Promise<boolean> => {
    const bundleResult = await loadSettingsBundle();
    if (!bundleResult.ok) return false;
    const bundle = bundleResult.data;
    const saveResult = await saveSettings(
      { ...bundle.general, language: currentLang },
      bundle.appearance,
    );
    return saveResult.ok;
  };

  const handleStart = async () => {
    if (isRunning) return;
    setIsRunning(true);
    setFailedIndex(null);
    setErrorMessage(null);

    const saved = await persistLanguage();
    if (!saved) {
      setErrorMessage(
        copyLang('Não foi possível salvar o idioma escolhido.', 'Could not save the chosen language.'),
      );
      setIsRunning(false);
      return;
    }

    for (let index = 0; index < definitions.length; index += 1) {
      if (!mountedRef.current) return;
      const definition = definitions[index];
      setSteps((previous) =>
        previous.map((item, position) =>
          position === index ? { ...item, status: 'running', message: '' } : item,
        ),
      );
      const result = await runSplashStep(kind, definition.id);
      if (!mountedRef.current) return;

      if (!result.ok) {
        setSteps((previous) =>
          previous.map((item, position) =>
            position === index
              ? { ...item, status: 'failed', message: copyLang(GENERIC_FAILURE['pt-BR'], GENERIC_FAILURE.en) }
              : item,
          ),
        );
        setFailedIndex(index);
        setIsRunning(false);
        return;
      }

      const data = result.data;
      const nextStatus: 'pending' | 'running' | 'done' | 'failed' =
        data.status === 'ok' ? 'done' : 'failed';
      setSteps((previous) =>
        previous.map((item, position) =>
          position === index
            ? {
                ...item,
                status: nextStatus,
                message: nextStatus === 'failed' ? (data.message || '') : '',
              }
            : item,
        ),
      );
      if (nextStatus === 'failed') {
        setFailedIndex(index);
        setIsRunning(false);
        return;
      }
    }

    if (mountedRef.current) {
      setIsRunning(false);
      onDone();
    }
  };

  const handleRetry = () => {
    setFailedIndex(null);
    setErrorMessage(null);
    setIsRunning(false);
    setSteps(
      definitions.map((definition) => ({
        id: definition.id,
        status: 'pending' as const,
        message: '',
      })),
    );
  };

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  return (
    <div className={styles.shell}>
      <div className={styles.ambient} aria-hidden="true" />
      <div className={styles.topBar}>
        <div className={styles.langSwitch}>
          <button
            type="button"
            className={`${styles.langButton} ${currentLang === 'pt-BR' ? styles.langActive : ''}`}
            onClick={() => handleLanguageChange('pt-BR')}
            disabled={currentLang === 'pt-BR'}
            aria-label="Português (Brasil)"
          >
            PT-BR
          </button>
          <button
            type="button"
            className={`${styles.langButton} ${currentLang === 'en' ? styles.langActive : ''}`}
            onClick={() => handleLanguageChange('en')}
            disabled={currentLang === 'en'}
            aria-label="English"
          >
            EN
          </button>
        </div>
      </div>
      <div className={styles.center}>
        <h1 className={styles.brandName}>ZENTRA</h1>
        <p className={styles.tagline}>THE NEXT GENERATION</p>
        <div className={styles.divider} aria-hidden="true" />
        <h2 className={styles.welcome}>{currentCopy('welcome')}</h2>
        <p className={styles.lead}>{currentCopy('lead')}</p>
        <p className={styles.caption}>{currentCopy('caption')}</p>
        <div className={styles.actions}>
          <button
            type="button"
            className={styles.startButton}
            onClick={handleStart}
            disabled={isRunning}
            aria-busy={isRunning}
          >
            {isRunning ? (
              <>
                <span className={styles.spinner} aria-hidden="true" />
                {currentCopy('start').replace('→', '…')}
              </>
            ) : (
              currentCopy('start')
            )}
          </button>
        </div>
      </div>
      {failedIndex !== null ? (
        <div className={styles.failureBox} role="alert">
          <p>{errorMessage || copyLang(CRITICAL_FAILURE['pt-BR'], CRITICAL_FAILURE.en)}</p>
          <div className={styles.actions}>
            <button type="button" className={styles.secondaryButton} onClick={handleRetry}>
              {currentCopy('retry')}
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
