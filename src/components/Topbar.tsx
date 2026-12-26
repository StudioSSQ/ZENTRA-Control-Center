import styles from './Topbar.module.css';

export function Topbar() {
  return (
    <header className={styles.topbar}>
      <div className={styles.heading}>
        <span className={styles.eyebrow}>Painel principal</span>
        <h1>Visão geral</h1>
        <p>Core local, provedores e atividade recente.</p>
      </div>
    </header>
  );
}
