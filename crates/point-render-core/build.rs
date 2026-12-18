use std::fs;
use std::path::Path;

fn main() {
    let src_dir = "shaders/src";
    let spv_dir = "shaders/spv";

    fs::create_dir_all(spv_dir).expect("Não foi possível criar o diretório 'shaders/spv'");
    let dest_path = Path::new(spv_dir);

    let compiler = shaderc::Compiler::new().expect(
        "ERRO CRÍTICO: Não foi possível inicializar o compilador shaderc.",
    );

    let mut option = shaderc::CompileOptions::new()
        .expect("Falha ao inicializar as opcoes de compilador");
    option.set_target_env(
        shaderc::TargetEnv::Vulkan,
        shaderc::EnvVersion::Vulkan1_3 as u32,
    );

    let glob_pattern = format!("{}/*", src_dir);

    for entry in glob::glob(&glob_pattern).expect("Falha ao ler o padrão glob") {
        if let Ok(path) = entry {
            println!("cargo:rerun-if-changed={}", path.display());

            let shader_kind = match path.extension().and_then(|s| s.to_str()) {
                Some("vert") => shaderc::ShaderKind::Vertex,
                Some("frag") => shaderc::ShaderKind::Fragment,
                Some("comp") => shaderc::ShaderKind::Compute,
                _ => continue,
            };

            let source = fs::read_to_string(&path).unwrap_or_else(|_| {
                panic!("Falha ao ler o shader: {}", path.display());
            });

            let spirv = compiler
                .compile_into_spirv(
                    &source,
                    shader_kind,
                    path.to_str().unwrap(),
                    "main",
                    Some(&option),
                )
                .unwrap_or_else(|e| {
                    panic!(
                        "FALHA AO COMPILAR o shader: {}. Erro: {}",
                        path.display(),
                        e
                    );
                });

            let out_filename = format!("{}.spv", path.file_name().unwrap().to_str().unwrap());
            let out_path = dest_path.join(out_filename);

            fs::write(&out_path, spirv.as_binary_u8())
                .expect("Falha ao escrever o shader compilado");
        }
    }
}
