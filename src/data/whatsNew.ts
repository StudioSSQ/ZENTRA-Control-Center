export interface WhatsNewEntry {
  version: string;
  date: string;
  changesPt: string[];
  changesEn: string[];
}

// Historico de novidades exibido no passo de What's New da migracao e em
// Configuracoes > Sobre. A primeira entrada e a versao atual (2.1.1.0).
export const WHATS_NEW_HISTORY: WhatsNewEntry[] = [
  {
    version: '2.1.1.0',
    date: '2026-12-29',
    changesPt: [
      'Licença alterada para Apache License 2.0 — uso comercial permitido (antes restrito a uso não-comercial).',
      'Termos de uso atualizados; novo aceite obrigatório na próxima abertura.',
      'Sem mudanças funcionais nesta versão.',
    ],
    changesEn: [
      'License changed to Apache License 2.0 — commercial use permitted (previously restricted to noncommercial use).',
      'Terms of use updated; new acceptance required on next launch.',
      'No functional changes in this release.',
    ],
  },
  {
    version: '2.1.0.0',
    date: '2026-12-24',
    changesPt: [
      'Primeira versão estável do ZENTRA Control Center 2.1.0.0.',
      'Roteador local funcional: proxy com fallback, token de acesso, teste de conexão, aliases de modelo e auto-start.',
      'Licença PolyForm Noncommercial 1.0.0: uso não-comercial livre; uso comercial exige licença separada.',
      'Sem telemetria mantida.',
      'Reaceite dos termos de uso obrigatório na próxima abertura.',
    ],
    changesEn: [
      'First stable release of ZENTRA Control Center 2.1.0.0.',
      'Functional local router: proxy with fallback, access token, connection test, model aliases and auto-start.',
      'PolyForm Noncommercial License 1.0.0: free noncommercial use; commercial use requires a separate license.',
      'No telemetry maintained.',
      'Mandatory terms re-acceptance on next launch.',
    ],
  },
  {
    version: '2.1.0.0-teste.2',
    date: '2026-12-22',
    changesPt: [
      'Áreas demonstrativas agora mostram dados reais quando disponíveis; cartões que dependem do Core exibem estado honesto.',
    ],
    changesEn: [
      'Demonstrative areas now show real data when available; cards that depend on the Core show an honest state.',
    ],
  },
  {
    version: '2.1.0.0',
    date: '2026-12-20',
    changesPt: [
      'Adicione aplicativos pelo botão "Adicionar cliente" ou importando um arquivo de cliente.',
      'Ao adicionar, informe o nome do aplicativo e, se quiser, a pasta de configuração e o endereço local do serviço.',
      'Novos aplicativos aparecem na lista na hora, sem reiniciar o ZENTRA.',
      'A tela mostra de onde cada aplicativo veio: embutido no ZENTRA ou adicionado por você.',
      'Novo visual com a identidade da versão 2.1.0.0.',
    ],
    changesEn: [
      'Add applications with the "Adicionar cliente" button or by importing a client file.',
      'When adding, enter the application name and, optionally, the configuration folder and the local service address.',
      'New applications show up in the list right away, with no need to restart ZENTRA.',
      'The screen shows where each application came from: built into ZENTRA or added by you.',
      'New look with the version 2.1.0.0 identity.',
    ],
  },
  {
    version: '2.0.0.0',
    date: '2026-12-19',
    changesPt: [
      'Novo ZENTRA Control Center 2.0 com interface em Rust + Tauri 2 + React.',
      'Onboarding de primeiro acesso: boas-vindas, termos de uso, personalização e aviso de migração para quem vem da versão 1.0.1.10.',
      'Termos de utilização 2.0 (GPLv3) com aceite obrigatório e versão própria dos termos.',
      'Configurações completas: Geral, Aparência, Dados e backups, Provedores, Aplicativos conectados, Roteamento, Diagnóstico, Atualizações e Sobre.',
      'Backups seletivos no formato .zentra-backup com integridade SHA-256 e restauração com backup de segurança.',
      'Detecção real dos aplicativos OpenCode e Goose instalados no computador.',
      'Partes demonstrativas identificadas na interface: provedores, roteamento, sessões e estatísticas continuam em memória.',
    ],
    changesEn: [
      'New ZENTRA Control Center 2.0 with a Rust + Tauri 2 + React interface.',
      'First-run onboarding: welcome, terms of use, personalization and a migration notice for users coming from version 1.0.1.10.',
      'Terms of Use 2.0 (GPLv3) with mandatory acceptance and its own terms version.',
      'Complete settings: General, Appearance, Data and backups, Providers, Connected apps, Routing, Diagnostics, Updates and About.',
      'Selective .zentra-backup backups with SHA-256 integrity and restore with safety backup.',
      'Real detection of installed OpenCode and Goose applications.',
      'Demonstrative parts identified in the interface: providers, routing, sessions and statistics remain in memory.',
    ],
  },
  {
    version: '1.0.1.10',
    date: '2026-12-18',
    changesPt: [
      'Nova identidade visual Futurista Premium: fundo escuro sofisticado, roxo e violeta como cores de identidade.',
      'Grid de capacidades corrigido: abre a janela ao clicar em Configurar capacidades manualmente.',
      'Iluminação discreta, cartões modernos com transparência visual moderada.',
      'Bordas arredondadas, tipografia moderna e legível.',
      'Hierarquia visual clara e navegação intuitiva.',
    ],
    changesEn: [
      'New Futurista Premium visual identity: sophisticated dark background, purple and violet as identity colors.',
      'Capabilities grid fixed: opens the window when clicking Configure capabilities manually.',
      'Subtle lighting, modern cards with moderate visual transparency.',
      'Rounded borders, modern and legible typography.',
      'Clear visual hierarchy and intuitive navigation.',
    ],
  },
  {
    version: '1.0.1.0',
    date: '2026-12-17',
    changesPt: [
      'Interface visual modernizada com cartões escuros e acento roxo.',
      'Grid de provedores corrigido.',
      'Card de aplicativo de conversa sem truncar o nome.',
      'Tema escuro Aureon com acento #6D28D9.',
      'Contraste ajustado para >= 4,5:1 em todos os pares de cor.',
      'Logo roxa da aplicação.',
      'Configurações em cards arredondados sem corte de conteúdo.',
      'Roda do mouse rola páginas mesmo sobre grades de dados.',
    ],
    changesEn: [
      'Modernized visual interface with dark cards and purple accent.',
      'Providers grid fixed.',
      'Chat app card without truncating the name.',
      'Aureon dark theme with #6D28D9 accent.',
      'Contrast adjusted to >= 4.5:1 across all color pairs.',
      'Purple application logo.',
      'Settings in rounded cards without clipped content.',
      'Mouse wheel scrolls pages even over data grids.',
    ],
  },
];
