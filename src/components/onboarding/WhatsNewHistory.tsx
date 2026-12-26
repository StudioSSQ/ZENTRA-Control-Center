import { WHATS_NEW_HISTORY } from '../../data/whatsNew';
import type { Language } from '../../types';
import styles from './WhatsNew.module.css';

export function WhatsNewHistory({ lang }: { lang: Language }) {
  return (
    <div className={styles.history}>
      {WHATS_NEW_HISTORY.map((entry, index) => {
        const changes = lang === 'en' ? entry.changesEn : entry.changesPt;
        return (
          <section
            key={entry.version}
            className={`${styles.entry} ${index === 0 ? styles.entryCurrent : ''}`}
          >
            <header className={styles.entryHead}>
              <div className={styles.entryMeta}>
                <span className={styles.versionBadge}>v{entry.version}</span>
                <span className={styles.date}>{entry.date}</span>
              </div>
              <span className={index === 0 ? styles.currentTag : styles.previousTag}>
                {index === 0
                  ? lang === 'en'
                    ? 'Current version'
                    : 'Versão atual'
                  : lang === 'en'
                    ? 'History'
                    : 'Histórico'}
              </span>
            </header>
            <ul className={styles.changes}>
              {changes.map((change) => (
                <li key={change}>{change}</li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
