# scrobbler-status

**Português** | [English](README.en.md)

Plugin do [Sunbird](https://sunbird.tools/) para Windows que mostra no status do Discord a música reconhecida pelo [Web Scrobbler](https://webscrobbler.com/). Sem Last.fm Pro e sem programa separado.

```
Web Scrobbler  ──►  scrobbler-status  ──►  Status do Discord
```

## Requisitos

- Windows x86-64
- Discord Phoenix com o Sunbird
- A extensão Web Scrobbler no navegador

> Modificar o cliente do Discord contraria os termos de uso dele. Use este plugin por sua conta e risco.

## Instalação

1. Feche qualquer outro programa ou plugin que use a porta `5757`, como o `music-rpc.exe`.
2. Baixe o `scrobbler-status.wasm` na página de [Releases](https://github.com/Darkkforce/music-rpc/releases).
3. No Discord, abra **Configurações → Sunbird** e instale o arquivo.
4. Permita o **código nativo** quando o Sunbird perguntar. O plugin baixa a DLL e confere o SHA-256.
5. Preencha o **Application ID**, criado no [Discord Developer Portal](https://discord.com/developers/applications).
6. No Web Scrobbler, vá em **Contas → Webhook** e adicione `http://127.0.0.1:5757`.
7. Recarregue a aba da música e dê play.

## Configurações

| Opção | Descrição |
| --- | --- |
| Application ID | ID do seu aplicativo no Discord (obrigatório) |
| Porta | Porta local do webhook (padrão `5757`, mínimo `1024`) |
| Idioma | Português ou inglês |
| Guia de uso | Instruções passo a passo |
| Estado e erros | Servidor, conexão com o Discord e música atual |

## Comportamento

- O status aparece quando a música começa ou volta, e some quando você pausa.
- É removido 15 segundos depois do fim previsto da música. Sem duração conhecida, depois de 10 minutos, a menos que o Windows ainda mostre a mídia.
- Se você fechar a aba, ele some em cerca de 12 segundos, desde que o Windows tenha listado a música no controle de mídia.
- As atualizações são limitadas a 5 a cada 20 segundos.

## Como funciona

As regras, os prazos e os idiomas rodam em WebAssembly (`src/`). Uma pequena DLL nativa (`native/`) faz só o que o ambiente isolado não permite: escutar no localhost, falar com o canal RPC local do Discord e ler as sessões de mídia do Windows.

## Privacidade e segurança

O servidor escuta apenas em `127.0.0.1` e aceita pedidos de extensões do navegador, o que bloqueia páginas da web. Outras extensões, ou um programa local que forje os cabeçalhos, ainda conseguem enviar dados. As informações da música são enviadas ao Discord, e a capa é uma URL externa fornecida pelo Web Scrobbler.

## Limitações

- Avançar ou voltar a música não gera aviso, então a barra de progresso pode ficar errada.
- Com dois clientes do Discord abertos, o status pode aparecer no outro.
- Uma música iniciada antes de o plugin estar rodando só aparece depois de pausar e dar play.
- Se a porta estiver ocupada, escolha outra e atualize a URL no Web Scrobbler.

## Compilação

O plugin é compilado dentro de um clone do [Sunbird](https://github.com/sunbird-tools/sunbird), no commit `6d4f465`:

1. Copie esta pasta para `plugins/scrobbler-status`.
2. Copie `clone-sunbird/scrobbler_status.rs` para `crates/plugin-harness/tests/plugins/` e aplique `clone-sunbird/workspace.patch`.
3. Compile a DLL e o plugin:

```sh
cd plugins/scrobbler-status/native
cargo build --release --target x86_64-pc-windows-msvc
cd ../../..
cargo run -p plugin-pack -- plugins/scrobbler-status --out dist/
```

Se recompilar a DLL, publique o arquivo, grave o SHA-256 dele em `native.sha256`, atualize `LIBRARY_URL` em `src/plugin.rs` e recompile o plugin.

## Licença

[EUPL-1.2](LICENSE). As fontes consultadas durante o desenvolvimento estão em [SOURCES.md](SOURCES.md).
