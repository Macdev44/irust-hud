# iRust

- 🇺🇸 **[English](#english)**: [Getting started](#getting-started) · [What it shows](#what-it-shows) · [What you can change](#what-you-can-change) · [Changing the pit stop](#changing-the-pit-stop) · [Finding setups](#finding-setups) · [What the radar cannot know](#what-the-radar-cannot-know) · [If something goes wrong](#if-something-goes-wrong) · [Building](#building) · [License](#license)
- 🇧🇷 **[Português](#português)**: [Usar](#usar) · [O que mostra](#o-que-mostra) · [O que dá para ajustar](#o-que-dá-para-ajustar) · [Mudar o pit stop](#mudar-o-pit-stop) · [Procurar setups](#procurar-setups) · [O limite do radar](#o-limite-do-radar) · [Se algo sair errado](#se-algo-sair-errado) · [Compilar](#compilar) · [Licença](#licença)

![The HUD in demo mode](previa.png)

*Demo mode, with a simulated race. The pit block (58 / 60 km/h) is there for show: in the game it only appears near the pits and in them.*<br>
*Modo de demonstração, com uma corrida simulada. O bloco do box (58 / 60 km/h) está ali só para mostrar: no jogo ele só aparece perto do box e dentro dele.*

## English

Free, lightweight HUD for iRacing: a single `.exe` of about 1 MB, nothing to install. Written in Rust and drawn straight by the graphics card.

### Getting started

1. Download `iRust.exe` from [**Releases**](https://github.com/Macdev44/irust-hud/releases/latest) and open it. It sits in the Windows tray, among the hidden icons.
2. Run iRacing in *Borderless* mode. No external HUD shows up over exclusive full screen.
3. Get in the car and the HUD appears by itself. Get out and it goes away.

Click the tray icon for **Settings** or **Close**. `Ctrl+Shift+H` also opens Settings: drag the blocks (near the middle of the screen or the edge of a neighbour they line up by themselves), resize them with the mouse wheel, and click one to see [what you can change](#what-you-can-change).

Every change is saved right away and comes back the next time you open the program: positions, sizes, options and language. It lives in `%APPDATA%\iRust\layout.txt`, so replacing the `.exe` with a newer one keeps it. If you used it back when it was called HUD iRacing, your settings come along.

The program opens in English. **Settings** also has Portuguese, Spanish, French, Chinese, Hindi, Arabic and Bengali. Native speakers have not reviewed the translations yet: fixes are welcome in `src/lang.rs`.

Windows may warn that the publisher is unknown, because the program has no paid digital signature.

### What it shows

On from the start:

- **Radar**: whoever is beside you appears as a car, as far forward or back as they really are, with a warning that follows it. When someone is close ahead or behind, that end of your car lights up: yellow at first, turning red as they get closer. With nobody near, the radar is not on the screen.
- **Delta**: the gap to your best lap, on a bar that fills green to the right when you gain time and red to the left when you lose it. If iRacing has no lap stored yet, the HUD uses your best with that car and track since you opened it.
- **Standings**: the leader and the drivers around you, in your class, with places gained, gap and last lap (best lap in practice and qualifying). At the top, the lap or the time left, and your incidents against the limit; a flag takes the place of the incidents.
- **Relative**: whoever is around you on the track, with the gap and iRating.
- In both, whoever sets the fastest lap of the session in their class gets a **purple name** until the end of the next lap, or until someone in the class beats it.
- **Lap times** and sectors.
- **Dashboard**: gear, speed, revs, shift lights, fuel, how many laps it lasts and, in a race, how much fuel will be left or missing at the finish. **Pedals** with a trace of the last seconds.
- **Track map**: more than 460 iRacing layouts are built in, almost all with the pit lane from entry to exit, and show as soon as you get in the car. Cars in the pits are drawn on the pit lane. If a track is missing, the HUD draws it on your first full lap and keeps it for next time.
- **Pit lane**: from 500 m before the pits it shows how far the speed limit line is, the limit and your speed, which turns yellow and then red when it is time to brake. In the pits, your speed against the limit, the limiter and the distance to your box. Below, [what will be done at the stop](#changing-the-pit-stop). The distance starts with a `~`, meaning the line can be a little before or after that, until the HUD sees a car cross it on that track; from then on it is right and kept for next time.
- **Damage**: a car seen from above that lights up where it was hit, from yellow (light) to red (heavy), and whether iRacing says the repair is optional or required. In the box, how long the repair still takes. iRacing does not tell other programs *where* the car is damaged: the HUD works it out from the jolt of each hit, so take the place as an estimate. A touch that broke nothing fades after 10 seconds.

Turn on in Settings if you like:

- **Fuel**: average, last lap and highest use, how many laps each one gives and how much is spare or missing for the finish.
- **Weather**: dry or wet track, rain, temperatures and where the wind comes from relative to the car.
- **Last laps**: time, gap to the best and incidents of each one.
- **Session**: your incidents against the limit, laps or time left, time of day at the track and strength of field.

### What you can change

Every block has size, background opacity (except the radar and the map, which have no background) and the sessions it shows in: practice, qualifying or race. Besides that:

| Block | Options |
|---|---|
| Radar | how many metres away it warns (8 to 40), proximity warning, cars ahead and behind |
| Standings | how many drivers, places gained, gap to you or to the leader, lap time, iRating |
| Delta | compare with the best lap, today's best (since you opened the HUD) or the last one; how many seconds fill the bar; decimals; number below, above or hidden; length |
| Lap times | last lap, best lap, sectors |
| Relative | how many cars each side, iRating, lap time, cars in the pits |
| Pedals | trace and how many seconds it shows, clutch |
| Dashboard | shape (automatic: the flat end always faces the edge of the screen; or pill), shift lights, red background when it is time to shift, fuel |
| Track map | track width, car size, position number, cars in the pits |
| Fuel | use per lap, spare laps |
| Last laps | how many laps, incidents |
| Weather | wind |
| Session | time of day, strength of field |
| Pit lane | limiter, distance to your box, how far before the pits it shows (0 to 2000 m), pit stop list, the button for each key |
| Damage | show with no damage |

**General** has the language, the units (km/h, litres and °C, or mph, gallons and °F), a switch for the automatic alignment and **Show in replays**, off by default: with it on, the HUD also shows when you open a saved replay in iRacing. Replays carry no fuel, no spotter and no limiter, so the radar, the fuel block, the fuel on the dashboard, the limiter and the pit stop list stay hidden, and nothing seen in a replay is saved. It does not show when you rewind without leaving a live session.

### Changing the pit stop

While you drive, `Ctrl+Shift+↑` and `Ctrl+Shift+↓` pick a line and `Ctrl+Shift+←` and `Ctrl+Shift+→` change it: litres of fuel, which tires, windshield tear-off and fast repair. Right turns a switch on, left turns it off. Away from the pits, the first press only opens the list, which closes by itself after 8 seconds.

To use your wheel or controller, open **Settings**, **Pit lane**, click one of the four keys and press the button you want. Clicking it again goes back to the keyboard. Pick buttons iRacing does not use, because it receives the press too.

The list always shows what iRacing has set, even when you change it in the game's own black box.

### Finding setups

![The Setup page in Settings](setups.png)

The last page in Settings, **Setup**, shows the car and track of your session and tells you if the setup is fixed. Below are the sites to look in, with the price (free, paid or both) and the reliability: *high* when a known team makes the setups, *varies* when anyone can post. You can filter by both.

Click a site and it opens in your browser. On YouTube and Google the search already carries the car and track; on the others you pick them there. The iRacing forum asks for your iRacing login. Price and reliability describe the site, not each setup. The HUD downloads nothing, and the page costs nothing while it is closed.

### What the radar cannot know

iRacing does not tell other programs where cars are across the track. It gives the distance along the track and, when someone is beside you, whether they are on the left or on the right. So:

- only someone beside you is drawn as a car, while iRacing is warning about them;
- for someone ahead or behind, the radar shows that they are there and how close, but not on which side.

### If something goes wrong

- `iRust.exe --demo` shows the HUD with a simulated race, without the game.
- `iRust.exe --gravar` writes what the game reported, what the radar drew and each hit it felt to `%APPDATA%\iRust\radar.csv`. Attach that file when you report a problem with the radar or the damage.
- Errors go to `%APPDATA%\iRust\hud.log`.

### Building

With [Rust](https://rustup.rs) on Windows:

```
cargo test
cargo build --release
```

`tools/maps.py` (Python with numpy) rebuilds the maps and pit lanes when iRacing releases new tracks.

The HUD reads the shared memory that iRacing itself publishes for other programs. The only thing it changes in the game is the pit stop, when you press the keys, through the commands iRacing accepts for that. It does not use the internet: only your browser does, when you click a site on the setups page, and that site gets the car and track names.

### License

Code under [MIT](LICENSE). The Archivo font uses the [SIL Open Font License](assets/OFL.txt). The track layouts were converted from iRacing's own maps, which belong to iRacing.com; the list of them came from [racing-track-maps-vector](https://github.com/meowmachine/racing-track-maps-vector), and the cross-check and the missing tracks from [irDashies](https://github.com/tariknz/irdashies) ([MIT](assets/irdashies-LICENSE.txt), © 2024 Tarik Alani). Look inspired by the CMRT Essential HUD for Assetto Corsa, without any of its files. Independent project, not affiliated with iRacing.com or CMRT.

## Português

HUD grátis e leve para o iRacing: um `.exe` de cerca de 1 MB, sem instalar nada. Feito em Rust, desenhado direto pela placa de vídeo.

### Usar

1. Baixe o `iRust.exe` em [**Releases**](https://github.com/Macdev44/irust-hud/releases/latest) e abra. Ele fica na bandeja do Windows, nos ícones ocultos.
2. Deixe o iRacing em janela sem borda (*Borderless*). Em tela cheia exclusiva nenhum HUD externo aparece.
3. Entre no carro: o HUD aparece sozinho. Saiu do carro, ele some.

Clique no ícone da bandeja para abrir **Settings** ou **Close**. `Ctrl+Shift+H` também abre o Settings: arraste os blocos (perto do meio da tela ou da borda de um vizinho, eles se alinham sozinhos), mude o tamanho com a roda do mouse e clique num deles para ver [o que dá para ajustar](#o-que-dá-para-ajustar).

Cada mudança é salva na hora e volta quando você abre o programa de novo: posições, tamanhos, opções e idioma. Fica em `%APPDATA%\iRust\layout.txt`, então trocar o `.exe` por um mais novo não apaga nada. Se você usava quando ele se chamava HUD iRacing, seus ajustes vêm junto.

O programa abre em inglês. Em **Settings** dá para trocar para português, espanhol, francês, chinês, hindi, árabe ou bengali. As traduções ainda não foram revisadas por falantes nativos: correções são bem-vindas em `src/lang.rs`.

O Windows pode avisar que o programa é de editor desconhecido, porque ele não tem assinatura digital paga.

### O que mostra

Já vem ligado:

- **Radar**: quem está ao seu lado aparece como um carro, tão à frente ou atrás quanto está de verdade, com um aviso que o acompanha. Com alguém perto à frente ou atrás, essa ponta do seu carro acende: primeiro amarela, e vai ficando vermelha quanto mais perto. Sem ninguém por perto, o radar não fica na tela.
- **Delta**: diferença para a sua melhor volta, numa barra que enche de verde para a direita quando você ganha tempo e de vermelho para a esquerda quando perde. Se o iRacing ainda não tem uma guardada, o HUD usa a melhor que você fez com esse carro e nessa pista desde que ele abriu.
- **Classificação**: o líder e quem está perto de você, na sua classe, com posições ganhas, diferença e última volta (melhor volta no treino e na classificação). No alto, a volta ou o tempo que falta, e os seus incidentes contra o limite; se houver bandeira, ela toma o lugar dos incidentes.
- **Relative**: quem está perto de você na pista, com a diferença e o iRating.
- Nos dois, quem faz a volta mais rápida da sessão na classe dele fica com o **nome roxo** até o fim da volta seguinte, ou até alguém da classe bater o tempo.
- **Tempos** e setores.
- **Painel**: marcha, velocidade, giro, luzes de troca, combustível, quantas voltas ele rende e, na corrida, quanto combustível vai sobrar ou faltar no fim. **Pedais** com o traço dos últimos segundos.
- **Mapa da pista**: mais de 460 traçados do iRacing já vêm no programa, quase todos com o pit da entrada até a saída, e aparecem assim que você entra no carro. Quem está no box aparece no pit. Numa pista que falte, o HUD desenha o traçado na sua primeira volta completa e guarda para as próximas vezes.
- **Box**: a partir de 500 m antes do box, mostra quanto falta para a linha do limite de velocidade, o limite e a sua velocidade, que fica amarela e depois vermelha quando é hora de frear. No pit lane, a velocidade contra o limite, o limitador e a distância até a sua vaga. Embaixo, [o que será feito na parada](#mudar-o-pit-stop). A distância começa com um `~`, porque a linha pode estar um pouco antes ou depois, até o HUD ver um carro cruzar por ela naquela pista; daí em diante é certa e fica guardada.
- **Danos**: um carro visto de cima que acende onde foi batido, de amarelo (leve) a vermelho (forte), e se o iRacing diz que o reparo é opcional ou obrigatório. Na vaga, quanto falta do conserto. O iRacing não informa *onde* o carro está danificado: o HUD descobre pelo tranco de cada batida, então o lugar é uma estimativa. Um toque que não quebrou nada some em 10 segundos.

Para ligar no Settings, se quiser:

- **Combustível**: consumo médio, da última volta e o maior, quantas voltas cada um rende e quanto sobra ou falta para o fim.
- **Clima**: pista seca ou molhada, chuva, temperaturas e de onde vem o vento em relação ao carro.
- **Últimas voltas**: o tempo, a diferença para a melhor e os incidentes de cada uma.
- **Sessão**: os seus incidentes contra o limite, voltas ou tempo restante, hora na pista e força do grid.

### O que dá para ajustar

Todo bloco tem tamanho, transparência do fundo (menos o radar e o mapa, que não têm fundo) e em que sessões aparece: treino, classificação ou corrida. Fora isso:

| Bloco | Opções |
|---|---|
| Radar | a partir de quantos metros avisa (8 a 40), aviso de proximidade, carros à frente e atrás |
| Classificação | quantos pilotos, posições ganhas, diferença para você ou para o líder, tempo de volta, iRating |
| Delta | comparar com a melhor volta, a melhor de hoje (desde que o HUD abriu) ou a última; quantos segundos enchem a barra; casas decimais; número embaixo, em cima ou escondido; comprimento |
| Tempos | última volta, melhor volta, setores |
| Relative | quantos carros para cada lado, iRating, tempo de volta, carros no box |
| Pedais | gráfico e quantos segundos ele mostra, embreagem |
| Painel | formato (automático: a ponta reta fica sempre virada para a borda da tela; ou pílula), luzes de troca, fundo vermelho na hora de trocar, combustível |
| Mapa da pista | largura da pista, tamanho dos carros, número da posição, carros no box |
| Combustível | consumo por volta, voltas de reserva |
| Últimas voltas | quantas voltas, incidentes |
| Clima | vento |
| Sessão | hora na pista, força do grid |
| Box | limitador, distância até a vaga, a quantos metros do box aparece (0 a 2000), lista do pit stop, o botão de cada tecla |
| Danos | mostrar sem danos |

Em **Geral** ficam o idioma, as unidades (km/h, litros e °C, ou mph, galões e °F), a chave do alinhamento automático e **Mostrar em replays**, que vem desligada: com ela, o HUD também aparece quando você abre um replay salvo no iRacing. O replay não traz combustível, spotter nem limitador, então o radar, o bloco de combustível, o combustível do painel, o limitador e a lista do pit stop ficam escondidos, e nada visto num replay é salvo. Ele não aparece quando você volta a gravação sem sair de uma sessão ao vivo.

### Mudar o pit stop

Dirigindo, `Ctrl+Shift+↑` e `Ctrl+Shift+↓` escolhem a linha, e `Ctrl+Shift+←` e `Ctrl+Shift+→` mudam: litros de combustível, quais pneus, limpar o para-brisa e reparo rápido. Nas chaves, a direita liga e a esquerda desliga. Longe do box, a primeira tecla só abre a lista, que fecha sozinha depois de 8 segundos.

Para usar o volante ou o controle, abra **Settings**, **Box**, clique numa das quatro teclas e aperte o botão que quiser. Clicar de novo volta para o teclado. Escolha botões que o iRacing não usa, porque ele também recebe o aperto.

A lista mostra sempre o que está marcado no iRacing, mesmo quando você muda pela tela do próprio jogo.

### Procurar setups

A última página do Settings, **Setup**, mostra o carro e a pista da sessão e avisa se o setup é fixo. Embaixo ficam os sites onde procurar, com o preço (grátis, pago ou os dois) e a confiança: *alta* quando é feito por uma equipe conhecida, *varia* quando qualquer um publica. Dá para filtrar pelos dois.

Clique num site e ele abre no seu navegador. No YouTube e no Google a busca já vai com o carro e a pista; nos outros você escolhe os dois lá. O fórum do iRacing pede a sua conta do jogo. O preço e a confiança são do site, não de cada setup. O HUD não baixa nada, e a página não gasta nada enquanto está fechada.

### O limite do radar

O iRacing não informa a posição lateral dos outros carros. Ele diz a distância ao longo da pista e, quando alguém está ao seu lado, se é na esquerda ou na direita. Por isso:

- só aparece como carro quem está ao seu lado, enquanto o iRacing avisa;
- de quem está à frente ou atrás o radar mostra que há alguém e quão perto, mas não de que lado.

### Se algo sair errado

- `iRust.exe --demo` mostra o HUD com uma corrida simulada, sem o jogo.
- `iRust.exe --gravar` anota o que o jogo informou, o que o radar desenhou e cada batida sentida em `%APPDATA%\iRust\radar.csv`. Anexe esse arquivo ao relatar um erro do radar ou dos danos.
- Erros ficam em `%APPDATA%\iRust\hud.log`.

### Compilar

Com o [Rust](https://rustup.rs) no Windows:

```
cargo test
cargo build --release
```

`tools/maps.py` (Python com numpy) refaz os mapas e os pits quando o iRacing lança pistas novas.

O HUD lê a memória compartilhada que o próprio iRacing publica para programas externos. A única coisa que ele muda no jogo é o pit stop, quando você aperta as teclas, pelos comandos que o iRacing aceita para isso. Ele não usa a internet: só o seu navegador, quando você clica num site da página de setups, que recebe o nome do carro e da pista.

### Licença

Código em [MIT](LICENSE). A fonte Archivo usa a [SIL Open Font License](assets/OFL.txt). Os traçados das pistas foram convertidos dos mapas do iRacing, que pertencem à iRacing.com; a lista deles veio do [racing-track-maps-vector](https://github.com/meowmachine/racing-track-maps-vector), e a conferência e as pistas que faltavam, do [irDashies](https://github.com/tariknz/irdashies) ([MIT](assets/irdashies-LICENSE.txt), © 2024 Tarik Alani). Visual inspirado no CMRT Essential HUD, de Assetto Corsa, sem nenhum arquivo dele. Projeto independente, sem ligação com a iRacing.com nem com a CMRT.
