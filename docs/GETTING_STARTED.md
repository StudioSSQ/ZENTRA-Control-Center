# Primeiros passos — ZENTRA Control Center 2.1.1.0

Este guia ajuda a instalar e usar o ZENTRA Control Center pela primeira vez.

## O que é

O ZENTRA Control Center é um aplicativo desktop local para gerenciar, diagnosticar e conectar serviços e aplicativos de inteligência artificial no computador do usuário. Ele roda inteiramente no próprio computador (endereço local 127.0.0.1) e não envia dados de uso automaticamente para servidores externos.

## Requisitos do sistema

- Windows 10 ou 11 (64 bits) com WebView2 Runtime.
- Para compilar a partir do código-fonte: Node.js e npm, Rust e Cargo, ferramentas de build do Windows (MSVC Build Tools e Windows SDK).

## Compilar a partir do código-fonte

Não há instalador (MSI/NSIS) nesta fase. Para usar agora:

```bash
npm install
npm run build
npm run tauri -- build
```

O executável de produção será gerado na pasta de release do Tauri.

Não apresente um executável de desenvolvimento como lançamento oficial. Um instalador será disponibilizado em uma versão futura.

## Primeiro uso

Ao abrir o aplicativo pela primeira vez:

1. **Splash**: o aplicativo verifica o ambiente e os componentes instalados.
2. **Onboarding**: escolha o idioma, leia e aceite os termos, personalize a aparência e selecione a pasta de dados.
3. **Painel principal**: após o onboarding, você acessa Visão geral, Aplicativos, Provedores, Atividade e Configurações.

A pasta de dados armazena preferências, backups, logs e relatórios no computador do usuário. Ela pode ser alterada a qualquer momento em Configurações > Geral.

## Onde fica cada coisa

| Item | Localização |
|---|---|
| Executável | Pasta de release do Tauri (após build) |
| Dados do usuário | Pasta de dados escolhida (padrão: `%APPDATA%\zentra-control-center` ou `ZENTRA_DATA_DIR`) |
| Backups | Subpasta `backups` dentro da pasta de dados |
| Logs | Subpasta `logs` dentro da pasta de dados |
| Relatórios de diagnóstico | Subpasta `exports` dentro da pasta de dados |

## Licença

Este aplicativo está disponível sob a Apache License 2.0. Veja o texto completo no arquivo [`LICENSE`](../LICENSE) e o aviso de copyright em [`NOTICE`](../NOTICE).

Resumo: a Apache 2.0 é uma licença de código aberto (aprovada pela OSI) que permite uso comercial, uso pessoal, modificação, distribuição e criação de derivados, inclusive derivados fechados, desde que mantidos os avisos de copyright, patente e atribuição, a cópia da licença e a indicação de alterações em arquivos modificados. O software é fornecido sem garantias.

## Suporte

- Veja [`CONTRIBUTING.md`](../CONTRIBUTING.md) para saber como contribuir.
- Veja [`SECURITY.md`](../SECURITY.md) para a política de segurança.
- Veja [`docs/legal/PRIVACY.md`](legal/PRIVACY.md) para a política de privacidade.