# HUD iRacing

HUD grátis e leve para o iRacing: um `.exe` de menos de 1 MB, sem instalar nada. Feito em Rust, desenhado direto pela placa de vídeo.

*Free, lightweight iRacing overlay for Windows: radar, delta, standings, relative, fuel, pedals and shift lights in a single sub-1 MB `.exe`. The interface is in Portuguese.*

![O HUD no modo demonstração](previa.png)

## Usar

1. Baixe o `HUD-iRacing.exe` em **Releases** e abra. Ele fica na bandeja do Windows, nos ícones ocultos.
2. Deixe o iRacing em janela sem borda (*Borderless*). Em tela cheia exclusiva nenhum HUD externo aparece.
3. Entre no carro: o HUD aparece sozinho. Saiu do carro, ele some.

Clique no ícone da bandeja para abrir **Settings** (arrastar, mudar o tamanho com a roda do mouse, ligar e desligar blocos) ou **Fechar**. `Ctrl+Shift+H` também abre o Settings.

O Windows pode avisar que o programa é de editor desconhecido, porque ele não tem assinatura digital paga.

## O que mostra

- **Radar**: quem está perto, na distância real, e um aviso vermelho do lado em que há carro.
- **Delta**: diferença para a sua melhor volta. Se o iRacing ainda não tem uma guardada, o HUD usa a melhor que você fez desde que abriu.
- **Classificação** e **Relative**: posições ganhas, intervalos, última volta e iRating.
- **Tempos**, setores, **combustível** até o fim, **pedais**, marcha, velocidade, giro e luzes de troca.

### O limite do radar

O iRacing não informa a posição lateral dos outros carros. Ele diz a distância ao longo da pista e, quando alguém está ao seu lado, se é na esquerda ou na direita. Por isso:

- carro com lado confirmado aparece como um carro, daquele lado;
- carro perto com lado desconhecido aparece como um traço na distância dele, sem inventar um lado.

## Se algo sair errado

- `HUD-iRacing.exe --demo` mostra o HUD com uma corrida simulada, sem o jogo.
- `HUD-iRacing.exe --gravar` anota o que o jogo informou e o que o radar desenhou em `%APPDATA%\HUD iRacing\radar.csv`. Anexe esse arquivo ao relatar um erro do radar.
- Erros ficam em `%APPDATA%\HUD iRacing\hud.log`.

## Compilar

Com o [Rust](https://rustup.rs) no Windows:

```
cargo test
cargo build --release
```

O HUD só lê a memória compartilhada que o próprio iRacing publica para programas externos. Ele não altera o jogo nem envia nada pela internet.

## Licença

Código em [MIT](LICENSE). A fonte Archivo usa a [SIL Open Font License](assets/OFL.txt). Visual inspirado no CMRT Essential HUD, de Assetto Corsa, sem nenhum arquivo dele. Projeto independente, sem ligação com a iRacing.com nem com a CMRT.
