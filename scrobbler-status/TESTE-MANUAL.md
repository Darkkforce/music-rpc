# Teste manual

**Ainda não executado.** Preencha ao testar.

- Data:
- Windows (rode `winver`):
- Discord Phoenix (número da build, no rodapé das configurações):
- Sunbird (versão):
- Navegador e versão:
- Web Scrobbler (versão):

## Antes: teste da DLL sem o Discord
Feche o Discord por completo e rode, na pasta `dist`: `smoke.exe <hash>.dll`. Todas as linhas devem começar com `ok`.
(O teste usa a porta 5757 e um `discord-ipc-0` falso.)

## No Discord (confira o status por uma segunda conta)
| # | Passo | Esperado | OK? |
|---|---|---|---|
| 1 | Instalar e permitir o código nativo | "Estado e erros" mostra a porta 5757 | |
| 2 | Tocar uma música | Música, artista, capa e tempo | |
| 3 | Pausar | Status some | |
| 4 | Retomar | Status volta com o tempo certo | |
| 5 | Trocar de música várias vezes, rápido | Termina na música certa | |
| 6 | Fechar a aba tocando | Some em cerca de 12 s | |
| 7 | Deixar a música acabar sem próxima | Some até 15 s após o fim | |
| 8 | Desativar o plugin | Status some; `netstat -ano \| findstr 5757` vazio | |
| 9 | Reativar | Volta a funcionar na mesma porta | |
| 10 | Numa página web, no console: `fetch('http://127.0.0.1:5757',{method:'POST',mode:'no-cors',body:'x'})` | Nada muda no status | |
| 11 | Trocar o idioma e a porta | Textos mudam; a porta nova responde | |
| 12 | Repetir 2 e 3 no Firefox, se usar | Igual | |
