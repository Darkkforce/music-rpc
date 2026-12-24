# Fontes

Abertas durante o desenvolvimento (dezembro de 2026):

- Web Scrobbler, Webhook API: https://github.com/web-scrobbler/web-scrobbler/wiki/Webhook-API
- Discord, RPC (IPC, handshake, opcodes, SET_ACTIVITY): https://docs.discord.com/developers/topics/rpc
- Discord, eventos do Gateway (objeto activity; 5 atualizações a cada 20 s): https://docs.discord.com/developers/events/gateway-events
- Sunbird (README, `wit/`, `crates/sdk`, `crates/sdk-macros`, `crates/runtime`, `crates/loader`, `crates/plugin-harness`), commit 6d4f465: https://github.com/sunbird-tools/sunbird
- Microsoft, resultados de busca sobre o controle de mídia do sistema: https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession.trygetmediapropertiesasync e https://devblogs.microsoft.com/oldnewthing/20231108-00/?p=108980

Referências citadas no código, não abertas nesta sessão (confira): as páginas do Microsoft Learn de `GlobalSystemMediaTransportControlsSessionManager` e `PeekNamedPipe`.

Nenhum código de outro plugin de status foi copiado. Dependências: `sunbird-sdk`, `serde_json`, `windows` (Microsoft).

## Ponto a confirmar
A página de RPC diz que comandos exigem autenticação (erro 4006). Este plugin envia `SET_ACTIVITY` só com o handshake, contando com que o Rich Presence local aceite isso. Só o teste no Discord confirma. Se aparecer erro em "Estado e erros", é o primeiro suspeito.
