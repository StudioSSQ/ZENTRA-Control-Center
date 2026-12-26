# Política de privacidade — ZENTRA Control Center 2.1.0.0

**Última atualização:** 2026-12-19

1. **Sem telemetria.** O ZENTRA Control Center não envia dados automaticamente. Não há coleta de uso, análise remota nem envio de relatórios.
2. **Dados locais.** Preferências, perfil visual, backups, relatórios exportados e logs de diagnóstico ficam no computador do usuário, na pasta de dados escolhida na configuração inicial ou em Configurações > Geral (por padrão, `%APPDATA%\zentra-control-center`; o caminho real aparece em Configurações > Dados e backups). Quando o usuário escolhe outra pasta, essa escolha fica registrada apenas no arquivo local `data-location.txt` dentro de `%APPDATA%\zentra-control-center`.
3. **Logs de diagnóstico.** O registro estruturado fica desativado por padrão. Quando o usuário habilita, são gravados apenas eventos técnicos (componente, operação, resultado, duração, códigos). O ZENTRA não grava credenciais, tokens, cabeçalhos de autorização nem conteúdo privado de conversas.
4. **Conteúdo de aplicativos conectados.** A detecção de aplicativos lê caminhos de instalação, processos, portas locais e registro de instalação. A verificação de conexão usa a senha local do serviço apenas em memória e não a exibe nem grava. Nenhuma mensagem de conversa é lida nesta etapa.
5. **Exportação manual.** O botão “Exportar relatório” grava um arquivo local. O envio à equipe de suporte é decisão exclusiva do usuário.
6. **Backups.** Backups não incluem credenciais nesta versão. Backups ficam na pasta local de backups até que o usuário os mova ou apague.
7. **Contato.** Para dúvidas sobre privacidade, procure o responsável pelo ambiente onde o ZENTRA está instalado.
