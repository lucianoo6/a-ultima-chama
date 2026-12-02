# A ÚLTIMA CHAMA — uma campanha HD-2D no OCTO-ENGINE

Um jogo completo construído sobre o **OCTO-ENGINE** (Rust + `wgpu`): sprites de pixel art
num diorama 3D iluminado, com tilt-shift, bloom e ciclo dia/noite.
**Zero arquivos externos**: toda textura, sprite, fonte, fase e *até a música* é gerada por código.

> Há cem anos, o Devorador de Sóis engoliu o Sol. Só a Chama Ancestral, guardada nos
> lampiões de Sunshade, mantém as sombras longe. Esta noite, todos se apagaram.
> Você é **Lio**, aprendiz de acendedor de lampiões, e a sua lanterna ainda queima.

![Título](screenshots/01_titulo.png)

| | |
|---|---|
| ![Vila Sunshade](screenshots/02_vila.png) | ![Bosque dos Sussurros](screenshots/03_bosque.png) |
| ![Ruínas de Âmbar](screenshots/04_ruinas.png) | ![Cume do Eclipse](screenshots/05_chefe.png) |

## Baixar e jogar

Vá em **[Releases](../../releases/latest)** e baixe o arquivo do seu sistema:

| Sistema | Arquivo | Como abrir |
|---|---|---|
| Windows 10/11 | `A-Ultima-Chama-windows-x64.zip` | extraia e dê dois cliques em `A-Ultima-Chama.exe` (se o SmartScreen avisar: *Mais informações → Executar assim mesmo*) |
| Linux | `A-Ultima-Chama-linux-x64.zip` | extraia e rode `./a-ultima-chama` |
| macOS | — | compile a partir do código: `cargo run --release` (veja abaixo) |

Requisitos: placa de vídeo com Vulkan, DirectX 12 ou Metal (praticamente qualquer PC dos últimos 10 anos).
Não precisa instalar nada: arte, fases e som estão todos dentro do executável.

### Compilar o código

```
cargo run --release
```

Publicar uma nova versão: em **Actions → release → Run workflow**, informe a versão
(ex.: `v1.1.0`); ou crie e envie uma tag (`git tag v1.1.0 && git push origin v1.1.0`).
O GitHub Actions roda os testes, compila Windows e Linux e publica o release.

| Controle | Ação |
|---|---|
| WASD / setas | mover (relativo à câmera) |
| Shift | correr |
| Espaço / Enter | interagir, conversar, avançar diálogo, **segurar** para acender braseiros |
| F | **Clarão** — dissipa espectros e orbes por perto (recarrega em ~2,6 s) |
| X | reinicia os blocos do enigma (Fase III) |
| Q / E · roda do mouse · botão direito + arrastar | girar · zoom · orbitar a câmera |
| R / G (ou PageUp / PageDown) | inclinar a câmera |
| Esc / P | pausa (controles, opções gráficas, recomeçar, voltar ao título) |
| **H** | tela de **controles** (com uma dica da fase atual) — funciona no título, no jogo e na pausa |
| **N** | mostra/oculta o **minimapa** |
| 1 2 3 4 | liga/desliga profundidade de campo, bloom, sombras, vinheta |
| F11 · M | tela cheia · silenciar som |

O progresso (fases liberadas e brasas coletadas) é salvo automaticamente em
`%APPDATA%\ultima_chama\save.txt` (Windows) ou `~/.local/share/ultima_chama/save.txt`.

## A campanha

| Fase | Mecânica | Clima |
|---|---|---|
| **I · Vila Sunshade** | Tutorial: converse com os moradores e acenda os 9 lampiões; o Círculo do Amanhecer se abre no alto do morro | pôr do sol virando noite |
| **II · Bosque dos Sussurros** | Recupere 3 Sementes de Luz nas clareiras guardadas por **espectros de sombra**. Use o Clarão; lampiões acesos viram *checkpoints* e zonas seguras. Os espinhos do santuário só recuam com as 3 sementes | noite, névoa, vaga-lumes, cogumelos que brilham |
| **III · Ruínas de Âmbar** | **Enigma de empurrar blocos**: leve as 3 pedras rúnicas até as Placas do Sol para baixar o portão do templo (os pilares ajudam a "frear" as pedras) | tarde dourada no deserto, areia ao vento |
| **IV · Cume do Eclipse** | **Chefe final**: o Devorador de Sóis dispara orbes, abre poças de sombra e invoca espectros. Segure Espaço junto a cada um dos 4 braseiros; cada chama o fere. Ao cair, o eclipse se desfaz e o sol nasce | eclipse violeta → amanhecer |

**Cutscenes** feitas no próprio motor, com tarjas de cinema (ESC pula a qualquer momento):
o prólogo com os lampiões de Sunshade se apagando um a um, a chegada de Lio em cada fase
num facho de luz, o Círculo do Amanhecer despertando, os espinhos recuando, o portão do
templo afundando, a subida pelo facho ao concluir cada fase, a aparição do Devorador de
Sóis e, na vitória, o eclipse se desfazendo até o nascer do sol.

**Minimapa** (canto inferior direito): circular, centrado no herói e girando junto com a câmera.
Mostra trilhas, água e construções, lampiões apagados (laranja), sementes, braseiros, placas,
blocos, espectros por perto, o chefe e o portal quando abre. Objetivos fora do alcance
aparecem presos na borda, apontando a direção.

Extras: 5 **Brasas da Chama** escondidas nas fases I–III, tela de resultados por fase
(tempo, brasas, quedas), créditos com estatísticas, menu **Escolher fase** e o
**Modo diorama** (passeio livre pela vila com controle de horário: `[` `]`, `T`, `5`).

## O que foi adicionado ao motor

| Recurso | Onde |
|---|---|
| Máquina de estados do jogo, herói, inimigos, enigma, chefe, HUD, menus, save | `game.rs` |
| As 4 fases (terreno, estruturas, decoração, objetivos) | `levels.rs` |
| Fonte pixel 5×7 procedural com acentos do português + ícones; HUD, painéis, caixas de diálogo com efeito máquina de escrever | `ui.rs`, `shaders/ui.wgsl` |
| Passo de UI sobre a imagem final, malha dinâmica (blocos, portão), troca de mundo por fase, caixa de sombra ajustada à fase | `renderer.rs` |
| Fade, flash de dano, tremor de câmera, céu de eclipse com coroa | `post.wgsl`, `fx.wgsl` |
| Oclusores entre a câmera e o herói ficam "vazados" em xadrez (árvores, casas) | `common.wgsl` |
| Sprites inclinam o topo para *longe* da câmera e ficam de frente para ela (nada de personagem "achatado"); objetos altos como árvores inclinam menos | `camera.rs`, `sprite.wgsl` |
| Minimapa giratório e tela de controles | `game.rs` (`ui_minimap`, `ui_help`) |
| Sistema de cutscenes por roteiro (câmera, caminhadas, eventos, diálogos, pular com ESC) | `cutscene.rs` |
| Superfícies com brilho constante (runas, placas, blocos ativos) | `terrain.wgsl` |
| Novos tiles (arenito, basalto, runas, placas, chão de floresta, pedra com musgo) e sprites (espectros, chefe 72×88, braseiros, cactos, palmeiras, espinhos, sementes, brasas, herói com lanterna, novos NPCs) | `texture.rs`, `art.rs` |
| Áreas sólidas, bloqueios dinâmicos e tiles de penhasco por fase | `world.rs` |
| **Som 100% procedural**: sintetizador com efeitos e trilha generativa diferente para cada fase (escalas lídia, dórica, frígia, menor harmônica...) | `audio.rs` |

## Ferramentas para desenvolvimento

```
cargo test --release      # shaders, fonte, sintetizador e testes que JOGAM a campanha
cargo run --release -- --screenshot out.png --scene level3 --size 1920x1080
cargo run --release -- --screenshot walk.png --scene level2 --hold KeyW --frames 200
cargo run --release -- --dump-art pasta/    # exporta o atlas e a sprite sheet
cargo run --release -- --reel gameplay.mp4 --size 1920x1080   # grava o trailer de gameplay (precisa do ffmpeg)
```

Cenas para `--scene`: `title story level1 level2 level3 level4 dialog pause help clear dead boss puzzle ending cut1 cut2 cut3 cut4 victory ascend` (use `--advance 60` para avançar os diálogos das cutscenes).
O modo sem janela funciona em qualquer driver Vulkan, inclusive por software (mesa lavapipe).

Os testes incluem: alcançabilidade de todo objetivo a partir do início de cada fase,
garantia de que espinhos e portão não podem ser contornados, resolução do enigma
empurrando os blocos de verdade, derrota do chefe com os 4 braseiros até a tela final,
espectros causando dano e o Clarão dissipando-os, e navegação dos menus.

**Linux:** o som usa ALSA (`sudo apt install libasound2-dev` para compilar). Para compilar
sem som: `cargo run --release --no-default-features`. Sem dispositivo de áudio, o jogo
simplesmente roda em silêncio.
