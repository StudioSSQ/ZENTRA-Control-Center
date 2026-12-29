# Modelo de segurança — ZENTRA Control Center 2.1.1.0

Este documento descreve como o ZENTRA Control Center protege os dados do usuário e quais são suas limitações.

## Princípios

- **Execução local**: o aplicativo roda inteiramente no computador do usuário (endereço local 127.0.0.1). Não há telemetria externa e não há chamadas para servidores remotos.
- **Sem dados de uso enviados**: o ZENTRA não coleta nem transmite estatísticas de uso, métricas de desempenho ou informações de diagnóstico para servidores externos.
- **Requisições diretas aos provedores**: cada solicitação de inteligência artificial vai diretamente aos provedores escolhidos pelo usuário. O ZENTRA encaminha a requisição, mas não armazena o conteúdo da conversa.
- **Nenhum segredo em log**: chaves de API, tokens, senhas e cabeçalhos de autorização nunca são gravados em logs de diagnóstico.

## Armazenamento de dados

| Dado | Onde fica | Proteção |
|---|---|---|
| Preferências gerais | Pasta de dados do usuário (`settings.json`) | Acesso local, sem criptografia adicional |
| Perfil visual | Pasta de dados do usuário (`appearance.json`) | Acesso local |
| Credenciais de provedores | Pasta de dados do usuário | Armazenadas localmente; não enviadas para servidores externos |
| Backups | Subpasta `backups` da pasta de dados | Formato `.zentra-backup` v2 com DPAPI |
| Logs de diagnóstico | Subpasta `logs` da pasta de dados | Sem segredos, sem conteúdo de conversa |
| Relatórios de exportação | Subpasta `exports` da pasta de dados | Gerados manualmente pelo usuário |

## Credenciais de provedores externos

O ZENTRA permite configurar credenciais de provedores de IA (ex.: chaves de API). Essas credenciais:

- São armazenadas localmente na pasta de dados do usuário.
- São enviadas diretamente ao provedor correspondente quando o usuário faz uma requisição.
- Não são acessadas pelo ZENTRA para nenhum propósito além de encaminhar a requisição.
- Não são compartilhadas com terceiros.

O ZENTRA não se responsabiliza por bloqueios, suspensões, cobranças ou qualquer consequência decorrente do uso das credenciais ou violação de termos de terceiros. Cada provedor tem seus próprios termos e políticas; o usuário é responsável por respeitá-los.

## Limitações

- **Nenhuma segurança é absoluta**: mantenha o sistema atualizado e use senhas fortes para provedores externos.
- Alertas do Windows SmartScreen podem aparecer na primeira execução, pois os binários de lançamento não possuem certificado de código assinado por autoridade comercial. Verifique a integridade pelo hash SHA-256 publicado junto com o lançamento.
- Os binários de lançamento desta fase não possuem instalador assinado (MSI/NSIS).

## Reportar uma vulnerabilidade

Se você encontrou um possível problema de segurança, relate-o por meio de relatórios privados do GitHub (Security tab do repositório). Não publique detalhes da vulnerabilidade em issues públicas até que ela tenha sido analisada e corrigida.

## O que não é considerado vulnerabilidade

- Alertas do Windows SmartScreen na primeira execução.
- Uso de credenciais de provedores externos: cada provedor tem seus próprios termos e políticas; o usuário é responsável por respeitá-los.
- Nenhuma segurança é absoluta: mantenha o sistema atualizado e use senhas fortes para provedores externos.