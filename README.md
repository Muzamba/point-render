# Point Render

Renderizador de nuvens de pontos por path tracing em tempo real, escrito em Rust sobre Vulkan 1.3 (`ash`). O traçamento de raios e o pós-processamento rodam inteiramente em compute shaders, usando uma Linear Octree ordenada por códigos de Morton de 63 bits para acelerar a travessia dos voxels.

O pipeline divide o quadro em três estágios: `ray.comp` executa a travessia na octree, iluminação direta e indireta, sombras estocásticas e acumulação temporal (TAA) em buffers HDR (`R16G16B16A16_SFLOAT`) em esquema ping-pong; `present.comp` aplica tone mapping ACES Filmic, contraste e correção gamma antes de gravar na swapchain; e o passe de interface desenha janelas `egui` por cima da imagem com Dynamic Rendering.

## Requisitos

Para compilar e executar o projeto em Linux:

1. Toolchain Rust (edition 2024), instalada via [rustup](https://rustup.rs/).
2. SDK ou bibliotecas de desenvolvimento do Vulkan 1.3, além das ferramentas necessárias para compilar a crate `shaderc` durante o `build.rs` (o [LunarG Vulkan SDK](https://vulkan.lunarg.com/sdk/home) ou, em distros baseadas em Debian/Ubuntu, `sudo apt install vulkan-tools libvulkan-dev vulkan-validationlayers-dev glslang-tools`).
3. Linker e compilador C configurados em `.cargo/config.toml` para `x86_64-unknown-linux-gnu`: `clang` e `mold`.
4. `git-lfs` (`git lfs pull`) para baixar os modelos `.ply` versionados no repositório.
5. `just` (`cargo install just`, opcional) para usar os atalhos do `justfile`, e `python3` (opcional) para regenerar o piso com `create_floor.py`.

## Modelos `.ply`

Os 9 modelos `.ply` referenciados pelo `justfile` e pela inicialização padrão (incluindo `assets/floor.ply` e `assets/thai3.ply`) são armazenados via Git LFS e baixados automaticamente ao clonar o repositório com o `git-lfs` instalado, ou manualmente com `git lfs pull`. Os demais arquivos `.ply` locais (como exportações `output_multicam.ply`) permanecem ignorados pelo `.gitignore`. Caso precise regenerar apenas o piso em `assets/floor.ply`, execute:

```bash
python3 create_floor.py
```

Também é possível usar as primitivas procedurais embutidas (`cube`, `sphere` ou `plane`) sem depender de arquivos externos.

## Estrutura do projeto

O workspace Cargo está organizado em três pacotes e dois arquivos auxiliares na raiz:

- `apps/point-render-cli/`: binário principal, loop de janela (`winit`), leitura de argumentos de linha de comando, atalhos de teclado e interface `egui`.
- `crates/point-render-core/`: inicialização do Vulkan (`ash` e `gpu-allocator`), swapchain, compute passes (`ray.comp` e `present.comp`), passe `egui`, câmera, luzes, exportação multi-câmera em `.ply` e captura de PNG.
- `crates/point-render-data/`: estruturas de pontos, geradores procedurais (`cube`, `sphere`, `plane`), carregamento de `.ply` (`ply-rs`) e construção da Linear Octree (`morton-encoding`).
- `create_floor.py`: gera o arquivo `assets/floor.ply`.
- `justfile`: comandos de execução para debug, release, presets, modos de visualização e benchmarks.

## Como executar

Com `just` na raiz do projeto:

| Comando | Descrição |
| :--- | :--- |
| `just run` | Compila em debug e executa com `RUST_LOG=info`. |
| `just fps` | Compila em release e executa com `RUST_LOG=info` (exibe relatórios da octree e logs). |
| `just fps-silent` | Compila em release com `RUST_LOG=off`. |
| `just debug` | Compila em debug com `RUST_LOG=trace`. |
| `just bug` | Compila em release com `RUST_LOG=debug,gpu_allocator=warn`. |
| `just d-run` | Compila em debug monitorando chamadas de `Drop` (`RUST_LOG=info,drop=debug`). |
| `just check` | Executa `cargo clippy`. |

Para passar argumentos diretamente ao binário via Cargo:

```bash
cargo run --release -- [OPÇÕES] [MODELOS...]
```

Opções aceitas na linha de comando:

- `--preset <1..12>`: inicia em uma das 12 etapas progressivas do pipeline.
- `--mode <0..8>`: inicia diretamente em um modo de visualização.
- `--depth <1..10>`: define a profundidade máxima de travessia na octree (LOD).
- `--res <LxA>`: trava a resolução interna de renderização (por exemplo, `1280x720`).
- `--no-floor`: oculta o piso reflexivo ao iniciar.
- `--bbox`: exibe a caixa delimitadora (AABB) das nuvens.
- `--glass`: aplica material dielétrico (vidro, IOR 1.5) na nuvem principal.
- `--glass-sphere`: carrega o modelo informado (ou `assets/thai3.ply` por padrão) junto com uma esfera procedural `sphere` configurada como vidro ao lado.
- `--no-hud`: inicia com o HUD de status oculto.

Nos argumentos posicionais de modelo, é possível informar caminhos `.ply` ou as primitivas procedurais `cube`, `sphere` e `plane` (`diagonal` também é aceito como alias de `plane`).

## Controles

A câmera funciona em modo livre (FPS), com o cursor capturado enquanto o modo de interface está desligado:

- `W`, `A`, `S`, `D`, `Espaço` e `Shift esquerdo`: movem a câmera no espaço 3D.
- Mouse: rotaciona a câmera (yaw e pitch).
- `,` e `.`: alternam entre as 10 câmeras geradas sobre uma esfera de Fibonacci ao redor da origem.
- `M` e `V`: salvam e restauram uma pose de câmera de referência.
- `C`: alterna qual fonte de luz está ativa para movimentação.
- `Setas`, `Shift direito` e `Control direito`: movem a luz selecionada nos eixos horizontais e verticais.
- `Control esquerdo`: alterna o modo UI (`egui`), liberando o cursor sem zerar a acumulação temporal do frame.
- `H`: mostra ou oculta o HUD no canto superior esquerdo.
- `P`: exporta `output_multicam.ply` em segundo plano com iluminação cozida a partir das 10 câmeras da esfera de Fibonacci.
- `F10`: alterna a resolução interna de renderização entre `800x600`, `1280x720`, `1600x900` e `1920x1080`.
- `F11`: imprime no terminal a tabela acumulada de desempenho (FPS, tempo de quadro, resolução, LOD, bounces e samples) em Markdown e LaTeX.
- `F12`: salva um PNG em `screenshots/` lendo diretamente o buffer HDR da GPU com tone mapping e correção gamma aplicados, sem o HUD.

## Modos de visualização

As teclas `F1` a `F9` selecionam o modo de saída do shader `ray.comp`:

| Tecla | Modo | Saída |
| :--- | :--- | :--- |
| `F1` | 0 | Pipeline principal de path tracing. |
| `F2` | 1 | Grid xadrez UV (teste inicial do compute shader). |
| `F3` | 2 | Cor base / albedo sem iluminação (unlit). |
| `F4` | 3 | Normais geométricas das faces do voxel (`geo_normal`). |
| `F5` | 4 | Normais suaves carregadas da nuvem (`visual_normal`). |
| `F6` | 5 | Heatmap de passos de travessia na Linear Octree. |
| `F7` | 6 | Mapa de profundidade primária (Z-buffer). |
| `F8` | 7 | Células e octantes da Linear Octree. |
| `F9` | 8 | Ordem linear dos pontos no `PointBuffer` (curva de Morton). |

## Alternância de recursos e etapas

Em tempo de execução, é possível ligar ou desligar cada técnica individualmente e navegar pelas etapas de construção:

| Tecla | Recurso |
| :--- | :--- |
| `1` | Inflação de voxel (`2.0x` nos modelos e `1.5x` no piso vs `1.0x` sem inflação). |
| `2` | Normais suaves do PLY (`visual_normal`) vs normais geométricas (`geo_normal`). |
| `3` | Correção do shadow terminator. |
| `4` | Iluminação difusa (Lambert). |
| `5` | Iluminação especular (Blinn-Phong). |
| `6` | Sombras raytraced na octree (`inShadow`). |
| `7` | Soft shadows estocásticas (Monte Carlo) vs hard shadows. |
| `8` | Reflexos no piso e refração em múltiplos bounces. |
| `9` | Acumulação temporal (TAA) com jitter subpixel. |
| `0` | Tone mapping ACES Filmic. |
| `-` | Correção gamma (`1.0 / gamma`). |
| `B` | Contorno da bounding box (AABB) de cada nuvem. |
| `F` | Exibição do piso reflexivo. |
| `L` | Esferas emissivas das fontes de luz. |
| `K` | Marcadores 3D e raios das 10 câmeras da esfera de Fibonacci. |
| `G` | Material dielétrico (vidro, IOR 1.5) na nuvem principal ou na esfera auxiliar quando há mais de duas nuvens na cena. |
| `[` e `]` | Diminui ou aumenta a profundidade máxima da octree (LOD 1 a 10). |
| `PageUp` / `PageDown` ou `=` | Volta ou avança entre os 12 presets cronológicos do pipeline. |
| `R` | Restaura as configurações da etapa 12. |

## Receitas do `justfile`

Os atalhos abaixo iniciam diretamente em um preset, modelo ou resolução específica (os comandos `tcc-*`, `mode-*` e `bench-*` aceitam `model="caminho/arquivo.ply"` como parâmetro opcional):

- Presets 1 a 12: `just tcc-1-grid`, `just tcc-2-octree-lvl4`, `just tcc-3-octree-lvl7`, `just tcc-4-heatmap`, `just tcc-5-voxels-cracks`, `just tcc-6-voxels-inflated`, `just tcc-7-flat-normals`, `just tcc-8-smooth-normals`, `just tcc-9-hard-shadows`, `just tcc-10-monte-carlo-1spp`, `just tcc-11-taa`, `just tcc-12-full`.
- Cenas com vidro: `just tcc-glass` (ou `just tcc-glass-sphere`) e `just tcc-glass-model`.
- Primitivas procedurais: `just cube`, `just sphere`, `just plane`, `just tcc-plane-cracks` e `just tcc-plane-inflated`.
- Modelos em `assets/`: `just dragon`, `just loot`, `just arvore`, `just flores`, `just thaidancer`, `just upscaled`, `just run-multi` e `just fps-multi`.
- Modos diretos: `just mode-albedo`, `just mode-normals-geo`, `just mode-normals-smooth`, `just mode-heatmap`, `just mode-depth`, `just mode-octree` (aceita `depth="6"`) e `just mode-morton`.
- Benchmarks por resolução: `just bench-800x600`, `just bench-720p` e `just bench-1080p`.
