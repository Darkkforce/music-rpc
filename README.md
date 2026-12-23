# music-rpc
<img width="397" height="148" alt="image" src="https://github.com/user-attachments/assets/513bb6a0-0989-410b-85a3-d1ebfdfa6c30" />

Mostre no Discord o que você está ouvindo no navegador, **sem Last.fm Pro**.

O music-rpc é um programa leve (consumo em torno de 2mb de memória) para Windows que fica na bandeja do sistema, recebe a música da extensão [Web Scrobbler](https://webscrobbler.com/) e a publica no seu perfil do Discord (Rich Presence).

```
Web Scrobbler  ──►  music-rpc (no seu PC)  ──►  Discord
```

## Recursos

- Status "Ouvindo" com música, artista, álbum e capa, quando disponíveis
- Barra de progresso com o tempo da música
- Atualiza logo que você troca de música e some quando você pausa ou fecha a aba
- Ícone na bandeja para ligar/desligar o status e iniciar com o Windows
- Ícone personalizável: coloque um `icone.ico` ao lado do programa
- Não precisa de senha, chave de API nem perfil público no modo padrão
- Também suporta Last.fm e ListenBrainz como fontes alternativas

## Instalação

Você precisa do Windows 64 bits, do app do Discord para desktop e do Web Scrobbler no navegador.

1. Baixe o `.zip` mais recente na página de **Releases** e extraia em uma pasta fixa.
2. Crie um aplicativo no [Discord Developer Portal](https://discord.com/developers/applications) e copie o **Application ID**.
3. Abra o `config.toml` no Bloco de Notas e preencha `application_id`.
4. Abra o `music-rpc.exe`. Um ícone aparece perto do relógio (às vezes dentro da setinha `^`).
5. Nas opções do Web Scrobbler, vá em **Contas → Webhook**, dê um nome, use a URL `http://127.0.0.1:5757` e clique em **Adicionar Webhook**.
6. Recarregue a aba da música e dê play.

> O executável não é assinado, então o SmartScreen pode exibir um aviso na primeira vez.

## Menu da bandeja

| Item | O que faz |
| --- | --- |
| Música atual | Mostra o que está tocando ou o erro do Discord |
| Mostrar no Discord | Liga e desliga o status |
| Iniciar com o Windows | Abre o programa ao entrar no Windows |
| Abrir configurações | Abre o `config.toml` |
| Recarregar configurações | Reabre o programa com o `config.toml` atualizado |
| Como conectar o Web Scrobbler | Mostra o passo a passo e o endereço do webhook |
| Sair | Fecha o programa e remove o status |


## Configuração

Depois de editar o `config.toml`, clique em **Recarregar configurações** no menu.

| Opção | Padrão no arquivo | Descrição |
| --- | --- | --- |
| `application_id` | vazio | ID do seu aplicativo no Discord (obrigatório) |
| `backend` | `"webscrobbler"` | `"webscrobbler"`, `"lastfm"`, `"listenbrainz"` ou `"listenbrainz-compatible"` |
| `webhook_port` | `5757` | Porta local que recebe o Web Scrobbler |
| `username` | vazio | Usuário do serviço; no modo `webscrobbler` é opcional |
| `share_username` | `false` | Botão com link para o seu perfil |
| `clickable_links` | `true` | Links na música, artista e álbum |
| `listening_status` | `true` | `true` mostra "Ouvindo"; `false`, "Jogando" |
| `name_format` | `"status-name"` | O que aparece como nome da atividade |
| `show_album_cover` | `true` | Exibe a capa |

Todas as opções estão comentadas em [`config.example.toml`](config.example.toml).

## Limitações

- Só aparece o que o Web Scrobbler reconhece.
- Se você avançar ou voltar a música sem pausar, a barra de progresso pode ficar desalinhada até a próxima pausa ou faixa.
- A detecção de aba fechada depende de o site aparecer no controle de mídia do Windows.
- Músicas iniciadas com o programa fechado só aparecem depois de pausar e dar play.

## Privacidade

- No modo `webscrobbler`, o programa escuta apenas em `127.0.0.1` e recusa pedidos vindos de páginas da web. As informações da música são enviadas ao Discord, e quem puder ver sua atividade verá a música.
- A última música fica salva em `estado.json`, na pasta do programa, para ser recuperada ao reabrir. A extensão envia os dados de cada música quando ela começa a tocar, sem repetir enquanto ela continua. Por isso, a última música fica salva. Se você reabrir o programa ou recarregar as configurações, o status volta sem precisar pausar e dar play. O arquivo fica só no seu computador e é apagado quando você pausa.

## Compilar do código

Instale o [Rust](https://rustup.rs) e rode:

```sh
cargo test
cargo build --release
```

O executável fica em `target/release/music-rpc.exe`. Copie `config.example.toml` para a mesma pasta com o nome `config.toml`.

## Créditos e licença

Derivado do plugin **MusicRichPresence** do [Vencord](https://github.com/Vendicated/Vencord) (Copyright © Sofia Lima, Vendicated e colaboradores). Distribuído sob a licença [GPL-3.0-or-later](LICENSE).

Este projeto não é afiliado ao Discord, ao Last.fm, ao ListenBrainz nem ao Web Scrobbler.
