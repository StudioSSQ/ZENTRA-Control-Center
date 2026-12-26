import { Activity, Cable, LayoutDashboard, Server, Settings, ShieldCheck } from 'lucide-react';
import zentraMark from '../assets/brand/zentra-mark.png';
import type { Language, SectionId } from '../types';
import styles from './Sidebar.module.css';

interface SidebarProps {
  activeSection: SectionId;
  version: string;
  lang?: Language;
  onNavigate: (section: SectionId) => void;
}

const NAV_ITEMS: Array<{
  id: SectionId;
  pt: string;
  en: string;
  icon: typeof LayoutDashboard;
}> = [
  { id: 'overview', pt: 'Visão geral', en: 'Overview', icon: LayoutDashboard },
  { id: 'clients', pt: 'Aplicativos', en: 'Applications', icon: Cable },
  { id: 'providers', pt: 'Provedores', en: 'Providers', icon: Server },
  { id: 'activity', pt: 'Atividade', en: 'Activity', icon: Activity },
  { id: 'settings', pt: 'Configurações', en: 'Settings', icon: Settings },
];

function BrandMark() {
  return <img className={styles.brandLogo} src={zentraMark} alt="ZENTRA" />;
}

export function Sidebar({ activeSection, version, lang = 'pt-BR', onNavigate }: SidebarProps) {
  const en = lang === 'en';
  return (
    <aside className={styles.sidebar} aria-label={en ? 'Main navigation' : 'Navegação principal'}>
      <div className={styles.brand}>
        <div className={styles.brandMark}>
          <BrandMark />
        </div>
        <div className={styles.brandText}>
          <span className={styles.brandName}>ZENTRA</span>
          <span className={styles.brandSub}>Control Center</span>
        </div>
      </div>

      <nav className={styles.nav} aria-label={en ? 'Dashboard sections' : 'Seções do painel'}>
        <span className={styles.navLabel}>{en ? 'Navigation' : 'Navegação'}</span>
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const isActive = activeSection === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className={`${styles.navItem} ${isActive ? styles.navItemActive : ''}`}
              aria-current={isActive ? 'page' : undefined}
              onClick={() => onNavigate(item.id)}
            >
              <Icon size={17} strokeWidth={1.9} aria-hidden="true" />
              <span>{en ? item.en : item.pt}</span>
            </button>
          );
        })}
      </nav>

      <div className={styles.infoCard}>
        <ShieldCheck size={18} strokeWidth={1.9} aria-hidden="true" />
        <div>
          <strong>{en ? 'Real local detection' : 'Detecção local real'}</strong>
          <p>
            {en
              ? 'Installed applications and providers are detected and configured on this machine.'
              : 'Aplicativos instalados e provedores são detectados e configurados nesta máquina.'}
          </p>
        </div>
      </div>

      <div className={styles.footer}>
        <span className={styles.version}>ZENTRA {version}</span>
        <span className={styles.footerNote}>{en ? 'Local use' : 'Uso local'}</span>
      </div>
    </aside>
  );
}
