# Greybox

[English](README.md)

**O Greybox é um editor 3D gratuito feito só para blockouts:** a versão cinza e simples de
um mapa, que você monta para testar tamanho e fluxo antes de fazer a arte. Desenhe blocos,
salas, muros, cercas, escadas, portas e janelas direto na vista 3D e exporte para FBX,
GLB, glTF, OBJ ou RBXM (Roblox Studio).

- **Rápido de construir:** arraste e solte para colocar a peça; tem roda de construir, uma
  tecla para cada ferramenta e linhas amarelas que mostram o que está alinhado.
- **Portas e janelas** que abrem a parede, param na profundidade que você quiser ou vêm
  como peça sólida, com topo reto, em arco ou em ogiva.
- **Muros e cercas** desenhados ponto a ponto, que dá para dobrar, trocar de estilo e
  fechar depois.
- **Pincel de presets:** segure o mouse e passe para espalhar árvores, pedras ou qualquer
  coisa que você salvou.
- **Edição no estilo do Blender:** G, R, T, edição de malha, chanfro, corte em laço e
  faca, com câmera no W A S D.
- **Clima, sombreamento, música e animações** para deixar o trabalho gostoso, tudo opcional.
- **Leve:** um programa nativo pequeno, escrito em Rust, para Windows, macOS e Linux.
- **Em português do Brasil e em inglês.**

![Vista 3D](docs/3d.png)
![Vista em planta](docs/plan.png)

## Baixar

Estes links sempre trazem a versão mais nova:

| Sistema | Arquivo | Como abrir |
| --- | --- | --- |
| Windows 10/11 | [greybox-windows-x86_64.exe](https://github.com/sqzee1/greybox/releases/latest/download/greybox-windows-x86_64.exe) | é só executar, não precisa instalar |
| macOS 11+ (Apple Silicon e Intel) | [greybox-macos-universal.zip](https://github.com/sqzee1/greybox/releases/latest/download/greybox-macos-universal.zip) | descompacte e arraste o **Greybox** para Aplicativos |
| Linux (x86_64) | [greybox-linux-x86_64.tar.gz](https://github.com/sqzee1/greybox/releases/latest/download/greybox-linux-x86_64.tar.gz) | extraia e rode `./greybox` |

As versões anteriores e o que mudou em cada uma estão na
[página de versões](https://github.com/sqzee1/greybox/releases).

Os programas não são assinados. No Windows, o SmartScreen pode pedir confirmação: clique
em *Mais informações → Executar assim mesmo*. No macOS, na primeira vez, clique com o
botão direito no app, escolha *Abrir* e confirme (ou rode
`xattr -cr "/Applications/Greybox.app"`).

Precisa de OpenGL 3.3 ou mais novo. No Linux funciona em Wayland e em X11.

## Idioma

A interface vem em **inglês** (padrão) e **português (Brasil)**. Para trocar, abra
**File → Settings and Shortcuts → General → Language** e escolha Português; muda na hora.
Em português, o caminho é **Arquivo → Configurações e atalhos → Geral → Idioma**.

## A interface

A vista 3D ocupa a janela toda e o resto flutua por cima.

- **Embaixo:** a barra com as ferramentas, a biblioteca de presets, o pincel e a roda de
  construir. As opções da peça (altura, espessura, estilo, cor...) aparecem logo acima.
- **Em cima, à esquerda:** menu, explorador e nome do arquivo; ao lado, união e
  agrupamento, grade, ângulo, colisão e modo de visualização.
- **Em cima, à direita:** 3D · Planta · Frente · Lado, wireframe, clima, música e exportar.
- **À esquerda:** o explorador, com tudo que está na cena (O esconde).
- **À direita:** as propriedades do que estiver selecionado.

![Roda de construir](docs/wheel.png)

Segure **Espaço**, aponte para uma peça e solte. Um toque rápido no Espaço pega de novo a
última peça. **F3** procura qualquer comando pelo nome. Segure **Z** para a roda de
visualização.

## Construir

| Tecla | Ferramenta |
| --- | --- |
| 1 | Bloco: arraste a base e solte |
| 2 | Muro ou cerca, ponto a ponto; aperte 2 de novo para o próximo estilo |
| 3 | Biblioteca de presets |
| 4 · 5 | Sala · Piso |
| 6 · 7 | Escada · Rampa: arraste no sentido da subida |
| 8 | Porta ou janela |
| 9 | Pincel de presets |
| 0 | Vão: arraste um retângulo em qualquer face |
| Ctrl+1–4 | Selecionar · Mover · Escala · Girar |

- **Altura:** ao soltar o mouse, a peça já é colocada com a altura da barra. Para mudar,
  segure **Ctrl** enquanto desenha e mova o mouse. Vale para blocos, muros, salas, pisos,
  escadas e rampas; no modo Subtrair, define a profundidade do recorte.
- **Uma coisa sobre a outra:** a base vai em cima do que estiver sob o mouse: o chão, o
  topo de uma peça ou o lado de uma parede.
- **Escadas e rampas** desenhadas até uma plataforma param no lado dela, na mesma altura.
- **Linhas amarelas** mostram quando algo alinha com outra peça. **Alt** ignora.
- **C segurado** faz o que você desenha ou arrasta pegar a rotação da peça sob o mouse.

![Desenhar seguindo uma peça girada](docs/align.png)

### Muros e cercas

![Muros e cercas](docs/walls.png)

Clique ponto a ponto. Clicar no primeiro ponto fecha o muro em volta; Enter, o botão
direito ou o último ponto de novo termina, e Backspace tira o último ponto. São cinco
estilos: muro, cerca, parede lisa, mureta e muralha. Começar na ponta solta de um muro
continua ele.

Depois de pronto, o muro continua editável: selecione e puxe as **bolinhas brancas** para
mover os pontos, ou um **losango azul** (ou duplo clique no muro) para criar outro. Del
tira o ponto escolhido. Estilo, altura, espessura, distância dos postes e fechar em volta
ficam nas propriedades, e as portas e janelas continuam no lugar.

### Portas, janelas e vãos

![Portas e janelas](docs/doors.png)

Porta e janela são a mesma ferramenta (8): no chão da parede é porta, mais alto é janela.
O topo pode ser reto, em arco ou em ogiva.

- **Negar ligado:** abre a parede. **Atravessa** abre até o outro lado; desligue para dizer
  a profundidade.
- **Negar desligado:** é uma porta ou janela sólida, com moldura, encaixada na parede.
  Marque Negar depois e ela vira a abertura, e vice-versa.

Arraste para deslizar pela parede ou soltar em outra; o buraco antigo se fecha. As bolinhas
mudam o tamanho, Del fecha, e as medidas ficam nas propriedades.

![Levando uma janela para outra parede](docs/move-window.png)

### Pincel de presets

![Pincel de presets](docs/brush.png)

Aperte **9**, clique na biblioteca nos presets que ele deve espalhar, segure o mouse e
passe pela cena. As peças pousam no que estiver embaixo e nunca uma em cima da outra.
Segure **Ctrl** (ou ligue a borracha) para tirar só o que o pincel pintou.

- **Shift + roda do mouse** muda o tamanho do círculo; **[** e **]** mudam a densidade.
- O painel da direita tem o espaço entre as peças, a variação de escala, a inclinação, o
  giro sorteado, o crescimento em manchas e a frequência de cada preset.
- Cada passada é um modelo só: dá para mover, esconder ou apagar inteira.

## Unir e recortar

- **Unir** (Ctrl+J) junta as peças selecionadas em uma só; **Separar** (P) desfaz.
- **Negar** (Ctrl+Shift+N, ou a caixinha nas propriedades): encaixe uma peça em outra e
  negue; ela vira na hora um buraco com a forma dela. Arraste o buraco para mover; a mesma
  tecla faz ele voltar a ser peça.
- **Modo Subtrair** (K): os blocos e rampas que você desenha recortam o que atravessam.
- **Recortar** (Ctrl+Shift+X): a peça selecionada corta o que atravessa e some.
- **Duplo clique** numa união abre as partes dela para editar; Esc conclui.

## Mover e editar, como no Blender

| Ação | Atalho |
| --- | --- |
| Mover · girar · escala | G · R · T; clique confirma, botão direito ou Esc cancela |
| Travar num eixo · valor exato | X, Y ou Z · digite o número |
| Duplicar e mover · repetir | Shift+D · Shift+R |
| Espelhar · girar 90° · inclinar 90° | Ctrl+M · Ctrl+R · Ctrl+T |
| Editar a malha da peça | Tab; lá dentro 1 · 2 · 3 para vértices, arestas e faces |
| Extrudar · inset · chanfro | E · I · Ctrl+B |
| Corte em laço · faca | Ctrl+R · K |
| Desfazer · refazer | Ctrl+Z · Ctrl+Y |
| Agrupar · desagrupar | Ctrl+G · Ctrl+U |
| Salvar a seleção como preset | Ctrl+P |
| Ajuda, com todos os atalhos | F1 |

![Edição de malha](docs/mesh.png)

**Câmera:** segure o botão direito para olhar e voe com W A S D, Q e E. **F** chega perto
da seleção deslizando; com as animações desligadas, vai direto. **V** troca entre 3D e
planta.

Todos os atalhos podem ser trocados em **Arquivo → Configurações e atalhos** (Ctrl+,).

## Clima, sombreamento e música

![Clima e sombreamento](docs/atmosphere.png)

A tecla **L** abre a janela de atmosfera: doze climas, que mudam só o céu, a luz, a névoa e
o que flutua no ar; sombreamento normal, cel shading, chapado e raio X; e dez faixas de
música, além das suas em `~/.config/greybox/music`. Nada disso vai para os arquivos
exportados. A velocidade das animações, e o botão para desligá-las, ficam em
**Configurações → Vista e efeitos**.

## Exportar

`Arquivo → Exportar` (Ctrl+E): FBX, GLB, glTF, OBJ e RBXM. No RBXM cada unidade do Greybox
é 1 stud, e portas, janelas e vãos retos com a peça já chegam abertos no Roblox Studio. Os
detalhes e limites do RBXM estão no [README em inglês](README.md#exporting).

Também dá para exportar sem abrir a janela:

```sh
greybox --export mapa.greybox mapa.fbx
greybox --export mapa.greybox mapa.glb 0.28   # terceiro argumento = escala
```

## Compilar

Precisa do Rust (stable). No Linux, também dos cabeçalhos do ALSA (`alsa-lib` no Arch,
`libasound2-dev` no Debian e no Ubuntu).

```sh
cargo run --release
cargo test
```

## Créditos

A roda de construir, o layout, as animações, o jeito de portas, muros e pincel
funcionarem, o clima, os sons da interface e os desenhos low-poly vêm do
[Pentagon Builder](https://github.com/ItsDeimox/pentagon-builder), do Deimox, um editor de
mapas para Godot, reescritos aqui em Rust. O código dele usa a licença MIT
([cópia](assets/LICENSE-pentagon-builder.txt)).

As músicas e dois dos sons (os de esticar) são **só para uso não comercial** e não podem
ser redistribuídos separadamente; veja
[LICENSE-MUSIC.txt](assets/music/LICENSE-MUSIC.txt) e
[LICENSE-SFX.txt](assets/sounds/LICENSE-SFX.txt). Para compilar sem eles:

```sh
cargo build --release --no-default-features
```
