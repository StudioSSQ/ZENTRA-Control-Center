# ZENTRA Control Center

![ZENTRA Control Center](assets/branding/banner.png)

Centro de controle local para provedores de IA, roteamento de requisições e integrações de aplicativos.

[![CI](https://github.com/StudioSSQ/ZENTRA-Control-Center/actions/workflows/ci.yml/badge.svg)](https://github.com/StudioSSQ/ZENTRA-Control-Center/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/StudioSSQ/ZENTRA-Control-Center)](https://github.com/StudioSSQ/ZENTRA-Control-Center/releases/latest)
[![Licença](https://img.shields.io/badge/license-Apache%202.0-blue)](LICENSE)
![Plataforma](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-blue)

Versão em inglês: [README.md](README.md)

---

## Sobre

O ZENTRA Control Center é um aplicativo desktop local para gerenciar, diagnosticar e conectar serviços e aplicativos de inteligência artificial no computador do usuário. Ele roda inteiramente no próprio computador (endereço local 127.0.0.1) e não envia dados de uso automaticamente para servidores externos.

Esta é a versão 2.1.1.0 do ZENTRA Control Center, da geração ZENTRA 2.1. Foi reconstruída do zero com interface React e núcleo em Rust (Tauri), sem dependência de código da versão anterior (ZENTRA Manager API 1.x).

O aplicativo se concentra no que realmente faz: gerenciar provedores de IA, roteamento de requisições, integrações com aplicativos conectados e o Core local.

---

## Principais funcionalidades

- Roteador local: proxy com fallback, token de acesso, teste de conexão, aliases de modelo e início com o Windows.
- Gerenciamento de provedores de IA: configuração, credenciais e cadeia de provedores.
- Aplicativos conectados: detecção de aplicativos instalados e gerenciamento de integrações.
- Atividade e diagnósticos: acompanhamento de eventos, verificação de porta, conflitos e estado do Core.
- Configurações: geral, aparência, dados e backups, provedores, aplicativos conectados, roteamento, diagnóstico, atualizações e sobre.
- Backups seletivos com verificação de integridade e restauração com cópia de segurança anterior.
- Tela de abertura com a marca do ZENTRA.
- Licença: Apache License 2.0 (código aberto; uso comercial, modificação, distribuição e derivados fechados permitidos, desde que mantidos os avisos de copyright, a cópia da licença e o aviso de alterações).

---

## Capturas de tela

![Visão geral tema escuro](assets/screenshots/01-overview-dark.png)
*Visão geral — tema escuro*

![Visão geral tema claro](assets/screenshots/02-overview-light.png)
*Visão geral — tema claro*

![Configurações gerais](assets/screenshots/03-settings.png)
*Configurações gerais*

![Gerenciamento de provedores](assets/screenshots/04-providers.png)
*Gerenciamento de provedores*

![Diagnóstico](assets/screenshots/05-diagnostics.png)
*Diagnóstico*

![Dados e backups](assets/screenshots/06-backups.png)
*Dados e backups*

---

## Requisitos do sistema

- Windows 10 ou 11 (64 bits) com WebView2 Runtime.
- Para compilar a partir do código-fonte: Node.js e npm, Rust e Cargo, ferramentas de build do Windows (MSVC Build Tools e Windows SDK).

---

## Arquitetura geral

O ZENTRA Control Center é dividido em duas camadas:

- **Frontend (React + TypeScript + Vite)**: interface de usuário, painéis de configurações, gerenciamento de provedores, aplicativos conectados, atividade e diagnósticos.
- **Núcleo (Rust + Tauri 2)**: roteador local (Core), servidor HTTP com autenticação por token, proxy com fallback, gerenciamento de credenciais de provedores, backups e onboarding.

O aplicativo roda exclusivamente em localhost (127.0.0.1). Cada solicitação de inteligência artificial vai diretamente aos provedores escolhidos pelo usuário.

---

## Aplicativos compatíveis

O ZENTRA detecta e se integra a aplicativos de conversa instalados no computador do usuário. A detecção lê informações locais de instalação, processos, portas locais e registro de instalação. O uso de aplicativos e provedores de terceiros está sujeito aos termos e licenças de cada um.

---

## Documentação

A documentação completa está na pasta [`docs/`](docs/):

- [`docs/legal/TERMS.md`](docs/legal/TERMS.md) — Termos de uso (português)
- [`docs/legal/TERMS.en.md`](docs/legal/TERMS.en.md) — Terms of use (English)
- [`docs/legal/PRIVACY.md`](docs/legal/PRIVACY.md) — Política de privacidade
- [`docs/BACKUP_AND_RESTORE.md`](docs/BACKUP_AND_RESTORE.md) — Backups e restauração
- [`docs/CLIENT_CONNECTIVITY.md`](docs/CLIENT_CONNECTIVITY.md) — Conectividade de aplicativos
- [`docs/DIAGNOSTICS.md`](docs/DIAGNOSTICS.md) — Diagnóstico
- [`docs/INTEGRATION_MATRIX.md`](docs/INTEGRATION_MATRIX.md) — Matriz de integração
- [`docs/PROVIDER_PROTOCOLS.md`](docs/PROVIDER_PROTOCOLS.md) — Protocolos de provedores
- [`docs/SESSION_CONTINUITY.md`](docs/SESSION_CONTINUITY.md) — Continuidade de sessões
- [`docs/SETTINGS_SPECIFICATION.md`](docs/SETTINGS_SPECIFICATION.md) — Especificação de configurações
- [`docs/CORE_DESIGN.md`](docs/CORE_DESIGN.md) — Projeto do núcleo
- [`docs/UPDATE_AND_MIGRATION.md`](docs/UPDATE_AND_MIGRATION.md) — Atualização e migração
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Arquitetura
- [`docs/legal/LICENSES.md`](docs/legal/LICENSES.md) — Licença e licenças de componentes de terceiros

---

## Download e execução

O ZENTRA Control Center é distribuído como executável portátil do Windows (`.exe`). Baixe `ZENTRA-Control-Center-2.1.1.0.exe` na [última release](https://github.com/StudioSSQ/ZENTRA-Control-Center/releases/latest), confira o SHA-256 com o arquivo `SHA256SUMS.txt` e execute. Não é necessário instalar — o aplicativo roda direto do arquivo baixado.

> **Nota:** esta versão do Windows não é assinada digitalmente. O Windows SmartScreen ou o Smart App Control podem exibir um aviso ou bloquear a execução. Confira o checksum SHA-256 e baixe somente pela release oficial do GitHub.

Um instalador NSIS está previsto para uma versão futura.

### Compilar a partir do código-fonte

Requisitos: Windows 10 ou 11 (64 bits) com WebView2 Runtime; Node.js e npm; Rust e Cargo; ferramentas de build do Windows (MSVC Build Tools e Windows SDK).

```bash
npm install
npm run build
npm run tauri -- build
```

O executável de produção é gerado na pasta de release do Tauri.

---

## Licença

Este aplicativo está disponível sob a Apache License 2.0. Veja o texto completo no arquivo [`LICENSE`](LICENSE) e o aviso de copyright no arquivo [`NOTICE`](NOTICE).

A Apache 2.0 é uma licença de código aberto (aprovada pela OSI). Ela permite uso comercial, modificação, distribuição e criação de trabalhos derivados, inclusive derivados fechados, desde que sejam mantidos os avisos de copyright, patente, marca e atribuição, incluída uma cópia da licença e indicadas claramente as alterações em arquivos modificados. Se houver arquivo `NOTICE`, seus avisos de atribuição devem ser incluídos. O software é fornecido no estado em que se encontra, sem garantias.

---

## Tratamento de dados

**Onde os dados são armazenados.** Preferências, backups, logs e relatórios ficam no computador do usuário, na pasta de dados escolhida (por padrão na pasta local de dados do aplicativo). A pasta pode ser alterada a qualquer momento em Configurações > Geral.

**Como funcionam as credenciais.** As credenciais de provedores de IA (ex.: chaves de API) são armazenadas localmente na pasta de dados do usuário. Elas são enviadas diretamente ao provedor correspondente quando o usuário faz uma requisição. O ZENTRA não acessa essas credenciais para nenhum propósito além de encaminhar a requisição, e não as compartilha com terceiros.

**Como ocorrem as requisições aos provedores externos.** Cada solicitação de inteligência artificial vai diretamente ao provedor escolhido pelo usuário. O ZENTRA encaminha a requisição HTTP do cliente para o provedor de destino e repassa a resposta. O ZENTRA não armazena o conteúdo da conversa.

**Quais dados podem sair do computador.** Somente as requisições que o usuário envia intencionalmente aos provedores de IA escolhidos. O ZENTRA não envia dados de uso, não faz telemetria externa e não transmite relatórios automaticamente. Relatórios de diagnóstico e backups são gerados localmente e só saem do computador se o usuário os exportar e enviar manualmente.

Nenhuma segurança é absoluta: mantenha o sistema atualizado e use senhas fortes para provedores externos.

---

## Suporte e comunicação de vulnerabilidades

- Veja [`CONTRIBUTING.md`](CONTRIBUTING.md) para saber como contribuir (issues, pull requests, testes).
- Veja [`SECURITY.md`](SECURITY.md) para a política de segurança e como reportar vulnerabilidades por meio de relatórios privados do GitHub.

---

ZENTRA Control Center • 2.1.1.0 — [GitHub](https://github.com/StudioSSQ) · [YouTube](https://www.youtube.com/@DilazgamerkDEV) · [Discord](https://discord.com/invite/dE69NBZX5V)
