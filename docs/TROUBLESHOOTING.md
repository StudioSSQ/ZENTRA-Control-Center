# Solução de problemas — ZENTRA Control Center 2.1.1.0

Este guia ajuda a resolver problemas comuns ao usar o ZENTRA Control Center.

## O aplicativo não inicia

| Sintoma | Possível causa | Solução |
|---|---|---|
| Janela não abre | WebView2 Runtime não instalado | Instale o [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) da Microsoft. |
| Erro de build | Dependências faltando | Execute `npm install` e verifique se Rust/Cargo estão instalados. |
| Lock de arquivo EXE | Outra instância do ZENTRA aberta | Feche somente o ZENTRA-alvo e repita o build. Não encerre processos OpenCode. |

## Pasta de dados

| Sintoma | Possível causa | Solução |
|---|---|---|
| Não consegue acessar a pasta de dados | Sem permissão de escrita | Verifique as permissões da pasta ou escolha outra pasta em Configurações > Geral. |
| Caminho inválido | Pasta movida ou excluída | Atualize o caminho em Configurações > Geral > Pasta de dados. |

## Backups

| Sintoma | Possível causa | Solução |
|---|---|---|
| Falha ao criar backup | Pasta de backups inacessível | Verifique o espaço em disco e as permissões da pasta de dados. |
| Falha ao restaurar | Backup corrompido ou incompatível | Use um backup anterior válido. O sistema cria um backup de segurança `pre-restore-*` antes de cada restauração. |

## Conectividade de aplicativos clientes

| Sintoma | Possível causa | Solução |
|---|---|---|
| Cliente não detectado | Manifesto não configurado | Importe ou crie o manifesto do cliente em Aplicativos conectados. |
| Falha na verificação de conexão | Cliente não está rodando | Inicie o aplicativo cliente e tente novamente. |
| Erro de autenticação | Token inválido ou expirado | Verifique as credenciais do cliente nas configurações de conectividade. |

## Diagnóstico

| Sintoma | Possível causa | Solução |
|---|---|---|
| Log vazio | Diagnóstico desligado por padrão | Ative o diagnóstico em Configurações > Diagnóstico. |
| Exportação falha | Pasta de exportação inacessível | Verifique as permissões da pasta de dados. |

## Quando nada resolve

1. Gere um relatório de diagnóstico em Configurações > Diagnóstico > Exportar.
2. Revise o relatório localmente (ele é sanitizado — não contém credenciais nem conteúdo de conversa).
3. Se precisar de suporte, envie o relatório por meio de relatórios privados do GitHub (Security tab do repositório).

## Licença

Este aplicativo está disponível sob a Apache License 2.0. Veja [`LICENSE`](../LICENSE) e [`NOTICE`](../NOTICE).