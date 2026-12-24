# scrobbler-status

**Português** | [English](README.en.md)

Plugin Sunbird (Windows x86-64) que mostra no Discord a música reconhecida pelo Web Scrobbler. Licença EUPL-1.2.

## Divisão do trabalho
O SDK do Sunbird tem `fetch` de saída e interceptação dos frames que o Discord envia, mas não abre porta, não define atividade, não abre pipes e não lê o controle de mídia. Só isso ficou em `native/` (DLL). Regras, prazos, idioma e limite de envio ficam no WebAssembly (`src/`).

## Publicar
A DLL é baixada de `LIBRARY_URL` (em `src/plugin.rs`), que aponta para o release `v0.6.0`. Sempre que recompilar a DLL, publique o arquivo, grave o SHA-256 dele em `native.sha256`, ajuste o endereço e recompile o plugin.

## Compilar (dentro de um clone do Sunbird)
Use o commit `6d4f465` do Sunbird. Copie esta pasta para `plugins/`, o teste de `clone-sunbird/` para `crates/plugin-harness/tests/plugins/` e aplique `clone-sunbird/workspace.patch`.

    cd plugins/scrobbler-status/native
    cargo build --release --target x86_64-pc-windows-msvc
    cd ../../..
    cargo run -p plugin-pack -- plugins/scrobbler-status --out dist/

A DLL entregue foi compilada com o alvo `x86_64-pc-windows-gnu`. Outra compilação tem outro hash.

## Comportamento
- `nowplaying` e `resumedplaying` mostram; `paused` da mesma aba remove; `scrobble` e `loved` são ignorados.
- Sem aviso de fim: remove na duração prevista + 15 s. Sem duração: 10 min, a menos que o Windows ainda mostre a mídia.
- Aba fechada: se o Windows tinha uma sessão com o título da música e ela some por 10 s, o status é removido; se voltar, reaparece. Se o título nunca bateu, vale só o prazo.
- No máximo 5 atualizações a cada 20 s; a mais recente vai assim que houver vaga.

## Segurança
O servidor escuta só em 127.0.0.1, exige `Origin` de extensão e `Host` local. Isso barra páginas da web. **Qualquer outra extensão instalada, ou um programa local que forje o cabeçalho, ainda consegue enviar avisos.** A capa é uma URL externa vinda do Web Scrobbler.

## Limitações
- Avançar ou voltar a música não gera aviso: a barra de tempo pode ficar errada.
- Com dois clientes do Discord abertos, o pipe `discord-ipc-0` pode ser o do outro.
- Se a porta estiver ocupada, troque a porta ou desative e ative o plugin depois de liberá-la.
