# scrobbler-status

**Português** | [English](README.en.md)

Plugin do [Sunbird](https://sunbird.tools/) para Windows que mostra no status do Discord a música que você está ouvindo. Por padrão ela vem do [Web Scrobbler](https://webscrobbler.com/), sem Last.fm Pro e sem programa separado. Também dá para usar o ListenBrainz ou o Last.fm como fonte.

```
Web Scrobbler, ListenBrainz ou Last.fm  ──►  scrobbler-status  ──►  Status do Discord
```

## Requisitos

- Windows x86-64
- Discord Phoenix com o Sunbird
- Conforme a fonte: a extensão Web Scrobbler no navegador; ou um usuário do ListenBrainz; ou um usuário do Last.fm com chave de API própria (exige Last.fm Pro)

> Modificar o cliente do Discord contraria os termos de uso dele. Use este plugin por sua conta e risco.

## Instalação

1. Feche qualquer outro programa ou plugin que use a porta `5757`, como o `music-rpc.exe`.
2. Baixe o `scrobbler-status.wasm` na página de [Releases](https://github.com/Darkkforce/music-rpc/releases).
3. No Discord, abra **Configurações → Sunbird** e instale o arquivo.
4. Permita o **código nativo** e o **acesso à rede (HTTP)** quando o Sunbird perguntar. O plugin baixa a DLL e confere o SHA-256. Quem vem da versão 0.1.0 precisa aprovar a permissão de rede, que é nova.
5. Preencha o **Application ID**, criado no [Discord Developer Portal](https://discord.com/developers/applications).
6. No Web Scrobbler, vá em **Contas → Webhook** e adicione `http://127.0.0.1:5757`.
7. Recarregue a aba da música e dê play.

## Configurações

| Opção | Descrição |
| --- | --- |
| Application ID | ID do seu aplicativo no Discord (obrigatório) |
| Fonte da música | Web Scrobbler (padrão), ListenBrainz ou Last.fm |
| Usuário do ListenBrainz | Só com a fonte ListenBrainz |
| Usuário do Last.fm e chave de API | Só com a fonte Last.fm |
| Botão de perfil | Nenhum (padrão), Last.fm, ListenBrainz ou Libre.fm |
| Usuário do perfil | Aparece quando há um serviço escolhido |
| Links no status | Título, artista e capa clicáveis (ligado por padrão) |
| Porta | Só com o Web Scrobbler. Porta local do webhook (padrão `5757`, mínimo `1024`) |
| Idioma | Português ou inglês |
| Guia de uso | Instruções passo a passo |
| Estado e erros | Servidor ou resultado da consulta, conexão com o Discord e música atual |
| powered by AudioScrobbler | Só com a fonte Last.fm: abre o Last.fm |

## Botão de perfil

Com um serviço e um usuário preenchidos, o status ganha um botão para o perfil público (`last.fm/user/…`, `listenbrainz.org/user/…` ou `libre.fm/user/…`). Segundo a documentação do Discord, o botão é visto pelos outros, não por você. Ele funciona com qualquer fonte e não faz consultas ao serviço.

## Fontes ListenBrainz e Last.fm

- O programa que envia suas músicas precisa mandar o "tocando agora". Só o scrobble no fim da faixa não basta.
- Não há barra de tempo, porque o plugin não sabe quando a faixa começou.
- ListenBrainz: consulta a cada 10 s com música e 15 s sem. Os cabeçalhos `X-RateLimit-*` são respeitados. A capa só aparece se a resposta trouxer `mbid_mapping`.
- Last.fm: consulta a cada 30 s com música e 60 s sem.
- Uma falha isolada mantém o status; duas seguidas o removem. As novas tentativas se espaçam até 5 minutos.
- Usuário inexistente ou chave recusada: o plugin para de consultar até você mudar a configuração. Veja "Estado e erros".
- Sem Application ID, nada é consultado.

## Links no status

O título abre a página da música, a segunda linha a do artista e a capa a do álbum. Os endereços nunca são montados a partir de nomes, e o site onde a música toca nunca é usado. Sem endereço ou identificador válido, ou acima de 256 caracteres, o campo fica sem clique.

| Fonte | Música | Artista | Álbum (na capa) |
|---|---|---|---|
| Web Scrobbler | `trackUrl` do Last.fm | `artistUrl` do Last.fm | `albumUrl` do Last.fm, se vier |
| Last.fm | endereço da resposta | endereço da resposta | sem link: a resposta não traz |
| ListenBrainz | MusicBrainz, por `recording_mbid` | ListenBrainz, pelo primeiro `artist_mbids` | ListenBrainz, por `release_group_mbid` |

No Web Scrobbler e no Last.fm só valem páginas de `last.fm/music/…`. A música vinda do ListenBrainz abre no MusicBrainz porque não encontrei documentação de uma página de música no ListenBrainz. A capa só é clicável quando há capa.

## Comportamento

Vale para o Web Scrobbler:

- O status aparece quando a música começa ou volta, e some quando você pausa.
- É removido 15 segundos depois do fim previsto da música. Sem duração conhecida, depois de 10 minutos, a menos que o Windows ainda mostre a mídia.
- Se você fechar a aba, ele some em cerca de 12 segundos, desde que o Windows tenha listado a música no controle de mídia.

Para todas as fontes, as atualizações são limitadas a 5 a cada 20 segundos.

## Como funciona

As regras, os prazos e os idiomas rodam em WebAssembly (`src/`). Uma pequena DLL nativa (`native/`) faz só o que o ambiente isolado não permite: escutar no localhost, falar com o canal RPC local do Discord e ler as sessões de mídia do Windows. As consultas ao ListenBrainz e ao Last.fm usam o HTTP do próprio Sunbird; a DLL não mudou nas versões 0.2.0 e 0.3.0.

## Privacidade e segurança

O servidor escuta apenas em `127.0.0.1` e aceita pedidos de extensões do navegador, o que bloqueia páginas da web. Outras extensões, ou um programa local que forje os cabeçalhos, ainda conseguem enviar dados. As informações da música são enviadas ao Discord, e a capa é uma URL externa fornecida pela fonte escolhida.

A permissão de rede do Sunbird vale para qualquer site. O plugin só consulta `api.listenbrainz.org` (fonte ListenBrainz) e `ws.audioscrobbler.com` (fonte Last.fm), sem seguir redirecionamentos, e abre `last.fm` no navegador se você apertar o botão de crédito. O `User-Agent` identifica o plugin e o endereço deste repositório.

A chave do Last.fm é mascarada na tela e vai na URL da consulta, sempre por HTTPS. Ela fica gravada com as configurações do Sunbird no seu computador; não encontrei criptografia no código do Sunbird que li, então não compartilhe esses arquivos.

## Limitações

- Avançar ou voltar a música não gera aviso, então a barra de progresso pode ficar errada.
- Com dois clientes do Discord abertos, o status pode aparecer no outro.
- Uma música iniciada antes de o plugin estar rodando só aparece depois de pausar e dar play.
- Se a porta estiver ocupada, escolha outra e atualize a URL no Web Scrobbler.
- Ao trocar do Web Scrobbler para outra fonte com o plugin ligado, o servidor local continua aberto (e ignorado) até desativar o plugin ou reiniciar o Discord.
- Mude o nome de usuário ou a chave e a consulta recomeça cerca de 2 segundos depois.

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

A DLL só precisa ser recompilada se `native/` mudar.

### Testes

```sh
(cd plugins/scrobbler-status && cargo test)
nu scripts/test-plugins.nu --windows <caminho do Discord.exe> scrobbler_status
```

Use `--windows`. Com outro cliente o harness pula este plugin e mostra "ok" sem rodar nada. Há também um teste de ponta a ponta para Linux em `clone-sunbird/e2e/`.

Se recompilar a DLL, publique o arquivo, grave o SHA-256 dele em `native.sha256`, atualize `LIBRARY_URL` em `src/plugin.rs` e recompile o plugin.

## Licença

[EUPL-1.2](LICENSE). As fontes consultadas durante o desenvolvimento estão em [SOURCES.md](SOURCES.md).
