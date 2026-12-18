# Justfile

# Execução em debug

run:
    RUST_LOG=info cargo run

d-run:
    RUST_LOG=info,drop=debug cargo run

debug:
    RUST_LOG=trace cargo run

# Execução em release

fps:
    RUST_LOG=info cargo run --release

fps-silent:
    RUST_LOG=off cargo run --release

bug:
    RUST_LOG=debug,gpu_allocator=warn cargo run --release

# Utilitários

check:
    cargo clippy

run-multi:
    RUST_LOG=info cargo run -- assets/thai3.ply assets/thai3.ply

fps-multi:
    RUST_LOG=off cargo run --release -- assets/thai3.ply assets/thai3.2.ply

# Etapas de construção do path tracer (presets 1 a 12)

# Etapa 1: Compute shader inicial (grid xadrez UV)
tcc-1-grid model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 1 {{model}}

# Etapa 2: Linear Octree nível 4 + AABB
tcc-2-octree-lvl4 model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 2 {{model}}

# Etapa 3: Linear Octree nível 7 + AABB
tcc-3-octree-lvl7 model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 3 {{model}}

# Etapa 4: Heatmap de travessia da octree
tcc-4-heatmap model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 4 {{model}}

# Etapa 5: Voxels sem inflação (1.0x, com rachaduras)
tcc-5-voxels-cracks model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 5 {{model}}

# Etapa 6: Voxels com inflação 2.0x (unlit)
tcc-6-voxels-inflated model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 6 {{model}}

# Etapa 7: Iluminação local com normais de cubo (geo_normal)
tcc-7-flat-normals model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 7 {{model}}

# Etapa 8: Normais suaves + correção do shadow terminator
tcc-8-smooth-normals model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 8 {{model}}

# Etapa 9: Sombras duras (raytraced hard shadows)
tcc-9-hard-shadows model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 9 {{model}}

# Etapa 10: Soft shadows Monte Carlo (1 SPP sem TAA)
tcc-10-monte-carlo-1spp model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 10 {{model}}

# Etapa 11: Acumulação temporal (TAA + jitter subpixel)
tcc-11-taa model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 11 {{model}}

# Etapa 12: Path tracing completo (multi-bounce + tone mapping ACES)
tcc-12-full model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 12 {{model}}

# Cena com modelo principal e esfera dielétrica ao lado
tcc-glass model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 12 --glass-sphere {{model}}

tcc-glass-sphere model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 12 --glass-sphere {{model}}

# Material de vidro aplicado diretamente ao modelo
tcc-glass-model model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --preset 12 --glass {{model}}

# Primitivas procedurais e modelos de teste

cube:
    RUST_LOG=info cargo run --release -- cube

sphere:
    RUST_LOG=info cargo run --release -- sphere

# Plano diagonal 45 graus para comparar voxels 1.0x vs inflação 2.0x
plane:
    RUST_LOG=info cargo run --release -- plane

tcc-plane-cracks:
    RUST_LOG=info cargo run --release -- --preset 5 plane

tcc-plane-inflated:
    RUST_LOG=info cargo run --release -- --preset 6 plane

dragon:
    RUST_LOG=info cargo run --release -- assets/Dragon.ply

loot:
    RUST_LOG=info cargo run --release -- assets/loot.ply

arvore:
    RUST_LOG=info cargo run --release -- assets/arvore.ply

flores:
    RUST_LOG=info cargo run --release -- assets/flores.ply

thaidancer:
    RUST_LOG=info cargo run --release -- assets/thaidancer.ply

upscaled:
    RUST_LOG=info cargo run --release -- assets/thaidancer.ply assets/resultado_aumentado_4_4_color.ply

# Modos de visualização direta

mode-albedo model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 2 {{model}}

mode-normals-geo model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 3 {{model}}

mode-normals-smooth model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 4 {{model}}

mode-heatmap model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 5 {{model}}

mode-depth model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 6 {{model}}

mode-octree depth="6" model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 7 --depth {{depth}} --bbox {{model}}

mode-morton model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --mode 8 --no-floor {{model}}

# Execuções com resoluções fixas para medição de desempenho

bench-800x600 model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --res 800x600 {{model}}

bench-720p model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --res 1280x720 {{model}}

bench-1080p model="assets/thai3.ply":
    RUST_LOG=info cargo run --release -- --res 1920x1080 {{model}}
