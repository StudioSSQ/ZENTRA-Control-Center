# Licenças de software — ZENTRA Control Center 2.1.1.0

**Última atualização:** 2026-12-29

## Licença do ZENTRA

O ZENTRA Control Center é disponibilizado sob a **Apache License, versão 2.0** (SPDX: `Apache-2.0`). O texto integral acompanha a distribuição no arquivo `LICENSE`.

Resumo (o texto oficial prevalece):

- **Permitido:** uso comercial, uso pessoal, modificação, distribuição e criação de trabalhos derivados, inclusive derivados fechados.
- **Condições:** preservar avisos de copyright, patente, marca e atribuição; incluir uma cópia da licença; indicar claramente os arquivos modificados; incluir os avisos do arquivo `NOTICE` quando presente.
- **Sem garantia:** o software é fornecido no estado em que se encontra, conforme a cláusula de isenção da Apache 2.0.

O aviso de copyright do projeto está no arquivo `NOTICE`.

## Componentes de terceiros

O ZENTRA Control Center usa os componentes de terceiros listados abaixo. As versões exatas estão em `package-lock.json` e `src-tauri/Cargo.lock`.

### Interface

| Componente | Versão | Licença |
|---|---|---|
| React / React DOM | 19.3.1 | MIT |
| TypeScript | 7.1.2 | Apache-2.0 |
| Vite | 8.4.4 | MIT |
| @vitejs/plugin-react | 6.3.1 | MIT |
| lucide-react | 1.94.0 | ISC |
| @tauri-apps/api | 2.13.0 | Apache-2.0 / MIT |

### Camada nativa

| Componente | Versão | Licença |
|---|---|---|
| Tauri | 2.13.1 | Apache-2.0 / MIT |
| serde / serde_json | 1.0.x | Apache-2.0 / MIT |
| sha2 | 0.11.x | Apache-2.0 / MIT |
| WebView2 Runtime | instalado no Windows | Termos da Microsoft |

## Observação

Os avisos completos de licença de cada dependência acompanham os pacotes originais nos cache local de dependências. Este resumo não substitui esses textos.
