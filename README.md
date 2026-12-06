# Greybox

Modelador 3D feito só para **blockout**: montar mapas com blocos cinzas, rápido, com
textura de grade de protótipo, controles no estilo do Roblox Studio e exportação para
FBX, GLB, glTF, OBJ e RBXM.

![Vista 3D](docs/3d.png)
![Vista de planta](docs/planta.png)

## Rodar

Binários prontos em `dist/`:

- Linux: `dist/greybox-linux-x86_64`
- Windows 10/11: `dist/greybox-windows-x86_64.exe` (arquivo único, sem instalador)

Compilar do código:

```sh
cargo run --release                                   # Linux ou Windows
cargo build --release --target x86_64-pc-windows-gnu  # .exe a partir do Linux (precisa do mingw-w64)
```

Para aparecer no lançador de aplicativos do Linux:

```sh
install -m755 target/release/greybox ~/.local/bin/greybox
rsvg-convert -w 256 -h 256 assets/greybox.svg -o ~/.local/share/icons/hicolor/256x256/apps/greybox.png
# e um ~/.local/share/applications/greybox.desktop com Exec, Icon=greybox e StartupWMClass=greybox
```

Precisa de OpenGL 3.3 ou mais novo. No Linux roda em Wayland e em X11.

## Controles

Os atalhos abaixo são os de fábrica. Todos podem ser trocados em
**Arquivo → Configurações e atalhos** (Ctrl+,): clique no atalho e pressione a nova
tecla. Cada ação aceita dois atalhos, e os menus e dicas passam a mostrar o que você
escolheu.

![Editor de atalhos](docs/atalhos.png)

**Câmera (igual ao Roblox Studio)**

| Ação | Controle |
| --- | --- |
| Olhar em volta | segurar o botão direito e mover |
| Voar | W A S D, Q desce, E sobe (Shift = devagar) |
| Zoom | roda do mouse |
| Deslizar a vista | botão do meio |
| Focar a seleção | F |
| Alternar 3D / planta | V (ou os botões 3D · Planta · Frente · Lado) |

**Ferramentas**

| Tecla | Ferramenta |
| --- | --- |
| 1 · 2 · 3 · 4 | Selecionar · Mover · Escala · Girar (Ctrl+1–4 também) |
| 5 | Bloco: arraste um retângulo no chão, em cima de uma peça ou numa parede (aí ele nasce saindo dela) |
| 6 | Parede: clique ponto a ponto; clique de novo no último ponto, botão direito ou Enter para terminar |
| 7 | Sala: arraste um retângulo, saem as quatro paredes (piso e teto opcionais) |
| 8 · 9 · 0 | Piso (arraste um retângulo) · Escada e Rampa (arraste na direção da subida) |
| barra | Pilar (clique no chão) · Porta (clique numa parede) · Janela (clique em qualquer ponto de parede, piso ou teto) |

**Altura com o mouse:** enquanto desenha um bloco, sala, piso, escada, rampa ou parede,
segure **Ctrl** e mova o mouse: a base fica travada e o mouse passa a puxar a altura.
Soltou o Ctrl, volta a ajustar a base. A tecla pode ser trocada para Shift ou Alt nas
configurações.

**Janelas:** a janela abre onde você clicar, na altura que quiser. Para todas ficarem na
mesma altura, ligue "Peitoril fixo" na barra da ferramenta.

**Edição**

| Ação | Atalho |
| --- | --- |
| Desfazer / refazer | Ctrl+Z / Ctrl+Y |
| Copiar, recortar, colar, duplicar | Ctrl+C / X / V / D |
| Girar 90° / tombar 90° | R / T |
| Renomear | F2 ou duplo clique no explorador |
| Agrupar em modelo / desagrupar | Ctrl+G / Ctrl+U |
| Unir / separar / marcar como negativa | Ctrl+Shift+G / Ctrl+Shift+U / Ctrl+Shift+N |
| Editar malha (vértices, arestas, faces) | M |
| Entrar no modelo para editar uma peça | duplo clique no modelo, Esc para sair |
| Excluir | Del |
| Salvar / abrir / novo / exportar | Ctrl+S / Ctrl+O / Ctrl+N / Ctrl+E |
| Salvar a seleção como preset | Ctrl+P |
| Ajuda | F1 |

Arrastar uma peça com a ferramenta Selecionar faz ela deslizar sobre as outras
superfícies: chão, topo de outras peças e também as laterais (passe o mouse na face da
parede e a peça gruda nela). Com **Encostar** ligado na barra, a peça para rente às
vizinhas em vez de atravessá-las; desligue para sobrepor peças de propósito.
Arrastar no vazio faz seleção em caixa. Shift ou Ctrl+clique soma à seleção.

![Encostar na parede](docs/encostar.png)

## Presets

Presets são estruturas guardadas para colocar de novo com um clique.

1. Selecione uma peça, várias peças ou um modelo e use **Salvar seleção como preset**
   (aba Presets, botão direito na cena ou Ctrl+P).
2. Na aba **Presets**, clique no preset. Uma prévia segue o mouse.
3. Clique na cena para colocar. Ele encosta no chão, em cima de outras peças ou numa
   parede. A tecla de girar (R) vira a prévia em 90°.

Cada preset pode variar sozinho a cada clique:

- **Rotação sorteada:** até quantos graus para cada lado, por eixo; com "Passo" em 90 só
  saem giros de 90°.
- **Tamanho sorteado:** fator mínimo e máximo por eixo, ou a mesma proporção nos três.
- **Cor sorteada:** variação de matiz, saturação e brilho.

A prévia já mostra o sorteio que será colocado; "Sortear de novo" troca. Os presets
ficam em `~/.config/greybox/presets.json` e valem para todos os projetos. O app já vem
com alguns de exemplo (bloco azul 8×8, caixote, cobertura, pedra e árvore).

![Presets](docs/presets.png)

## Organização

No explorador dá para renomear, arrastar peças para dentro de pastas e modelos, ocultar
(bolinha à direita da linha) e travar. A cor da peça fica no painel de propriedades.
**Pasta** só organiza; **Modelo** se comporta como uma peça só, e com duplo clique você
entra nele para mexer em uma peça específica.

## Unir e cortar

- **Unir** funde as peças selecionadas em uma malha só.
- Marque uma peça como **negativa** e una com outra para cortar um buraco.
- **Separar** devolve as peças originais.
- **Porta** e **Janela** fazem esse corte direto na parede.

## Exportar

`Arquivo → Exportar` (Ctrl+E). Em FBX, GLB, glTF e OBJ a escala multiplica o tamanho:
`1` mantém 1 stud = 1 unidade, `0,28` converte studs do Roblox para metros. O RBXM não
tem escala: o mapa entra no Roblox 1 para 1, cada unidade do Greybox é 1 stud.

| Formato | O que sai |
| --- | --- |
| FBX | binário 7.4, hierarquia, UVs, um material por cor |
| GLB / glTF | glTF 2.0, hierarquia, UVs, um material por cor |
| OBJ | geometria + arquivo `.mtl` |
| RBXM | Model com Part e WedgePart, ancoradas, com nome, cor e pastas |

Limites do RBXM, porque o Roblox não aceita malha livre nesse formato:

- uniões saem como Model com as peças de origem (as negativas ficam vermelhas e
  translúcidas, com "(negativa)" no nome), para refazer a união no Studio;
- peças com a malha editada saem como um Part do tamanho da caixa que as envolve.

Também funciona sem abrir a janela:

```sh
greybox --export mapa.greybox mapa.fbx        # o formato vem da extensão
greybox --export mapa.greybox mapa.glb 0.28   # terceiro argumento = escala (ignorada em .rbxm)
```

## Temas

Menu **Tema**: Grafite, Meia-noite, Carbono, Studio, Nord, Dracula, Gruvbox, Solarized,
Claro e Papel. A escolha fica salva em `~/.config/greybox/config.json`
(`%APPDATA%\greybox\config.json` no Windows).

## Desempenho

- A janela só redesenha quando algo muda: parado, o uso de processador é zero.
- Renderização em OpenGL com as peças agrupadas em poucos lotes; a grade é calculada
  no shader, sem nenhuma textura carregada.
- Desfazer guarda só o que mudou, então o histórico quase não ocupa memória.

## Testes

```sh
cargo test
```

Cobre o corte/união de sólidos, os atalhos (padrões sem conflito, troca e gravação), o
sorteio dos presets, a leitura do RBXM gerado com a biblioteca do Rojo (`rbx_binary`) e
grava uma cena de exemplo em todos os formatos em `target/export_test/`.
