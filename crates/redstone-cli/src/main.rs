use clap::{Parser, Subcommand};
use redstone_core::{
    BlockPos, InstanceId, InstancePath, ModuleId, NativeRegistry, ProbeRuntime, ProbeTarget,
    ProbeValue, Simulation, decode_module_bundle_json, decode_project_json,
    encode_module_bundle_json, encode_project_json, export_module_bundle, import_module_bundle,
    validate_project,
};
use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "redstone-cli", about = "Headless 3D Redstone Simulator CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 校验项目 JSON（无环模块依赖、端口绑定、外壳碰撞、ConfigSlot 兼容性）。
    Validate {
        file: PathBuf,
    },
    /// 加载项目 JSON 并推进指定刻数或直到稳态，打印探针边沿或 ASCII 逻辑分析仪波形。
    Run {
        file: PathBuf,
        #[arg(short, long, default_value_t = 40)]
        ticks: u64,
        #[arg(long)]
        until_stable: bool,
        /// 探针定义：支持顶层 `name=x,y,z` 或嵌套子世界 `name=1/2:x,y,z`
        #[arg(short, long)]
        probe: Vec<String>,
        /// 以 ASCII 逻辑分析仪时序波形展示采样结果
        #[arg(long)]
        ascii_wave: bool,
    },
    /// 导出自包含模块蓝图分享包（自动递归打包所有子模块依赖）。
    ExportModule {
        project_file: PathBuf,
        module_id: String,
        output_file: PathBuf,
    },
    /// 将分享的模块蓝图包导入目标项目 JSON。
    ImportModule {
        project_file: PathBuf,
        bundle_file: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
}

fn parse_probe_arg(raw: &str) -> Result<(String, InstancePath, BlockPos), String> {
    let (name, spec) = raw
        .split_once('=')
        .ok_or_else(|| format!("invalid probe '{raw}', expected name=[path:]x,y,z"))?;
    let (path, coords) = match spec.split_once(':') {
        Some((path_str, coord_str)) => {
            let mut ids = Vec::new();
            for seg in path_str.split('/').filter(|s| !s.is_empty()) {
                let id: u32 = seg
                    .parse()
                    .map_err(|e| format!("invalid instance id '{seg}' in '{raw}': {e}"))?;
                ids.push(InstanceId(id));
            }
            (InstancePath(ids), coord_str)
        }
        None => (InstancePath::root(), spec),
    };
    let parts: Vec<i32> = coords
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("invalid coordinates in '{raw}': {e}"))?;
    if parts.len() != 3 {
        return Err(format!("expected 3 coordinates in '{raw}'"));
    }
    Ok((
        name.to_string(),
        path,
        BlockPos::new(parts[0], parts[1], parts[2]),
    ))
}

fn render_ascii_wave(probe: &ProbeRuntime, total_ticks: u64) -> String {
    let mut out = String::with_capacity((total_ticks + 1) as usize);
    let mut cur_val = 0u8;
    let mut idx = 0usize;
    for t in 0..=total_ticks {
        while idx < probe.samples.len() && probe.samples[idx].tick <= t {
            cur_val = match probe.samples[idx].value {
                ProbeValue::Redstone(n) => n,
                ProbeValue::Bool(b) => if b { 15 } else { 0 },
                ProbeValue::Inventory { comparator, .. } => comparator,
            };
            idx += 1;
        }
        let ch = match cur_val {
            0 => '_',
            15 => '‾',
            n => char::from_digit(u32::from(n), 16)
                .unwrap_or('?')
                .to_ascii_uppercase(),
        };
        out.push(ch);
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Validate { file } => {
            let content = fs::read_to_string(&file)?;
            let project = decode_project_json(&content)?;
            let natives = NativeRegistry::new();
            match validate_project(&project, &natives) {
                Ok(()) => {
                    println!(
                        "OK: schema={} modules={} root_blocks={} root_instances={}",
                        project.schema_version,
                        project.modules.len(),
                        project.root.blocks.len(),
                        project.root.instances.len()
                    );
                }
                Err(errs) => {
                    eprintln!("Validation failed with {} error(s):", errs.len());
                    for e in errs {
                        eprintln!("  - {e}");
                    }
                    std::process::exit(1);
                }
            }
        }
        Commands::Run {
            file,
            ticks,
            until_stable,
            probe,
            ascii_wave,
        } => {
            let content = fs::read_to_string(&file)?;
            let project = decode_project_json(&content)?;
            let natives = NativeRegistry::new();
            let mut sim = Simulation::try_from_project(&project, &natives)?;

            let mut probe_ids = Vec::new();
            for raw in &probe {
                let (name, path, pos) = parse_probe_arg(raw)?;
                let id = sim.add_probe(name, ProbeTarget::BlockPower { path, pos });
                probe_ids.push(id);
            }

            if until_stable {
                let report = sim.run_until_stable(ticks);
                println!("tick={} outcome={:?}", report.tick, report.outcome);
            } else {
                let report = sim.step(ticks);
                println!(
                    "tick={} executed={} deltas={}",
                    report.tick,
                    report.ticks_executed,
                    report.deltas.len()
                );
            }

            let final_tick = sim.tick();
            for id in probe_ids {
                if let Some(p) = sim.probe(id) {
                    if ascii_wave {
                        println!(
                            "{:<12} | {}",
                            p.name,
                            render_ascii_wave(p, final_tick)
                        );
                    } else {
                        print!("probe {:<12}:", p.name);
                        for sample in &p.samples {
                            let v = match sample.value {
                                ProbeValue::Redstone(n) => format!("{n}"),
                                ProbeValue::Bool(b) => format!("{}", u8::from(b)),
                                ProbeValue::Inventory { comparator, total } => {
                                    format!("cmp={comparator}(n={total})")
                                }
                            };
                            print!(" @{}:{}", sample.tick, v);
                        }
                        println!();
                    }
                }
            }
        }
        Commands::ExportModule {
            project_file,
            module_id,
            output_file,
        } => {
            let content = fs::read_to_string(&project_file)?;
            let project = decode_project_json(&content)?;
            let bundle = export_module_bundle(&project, &ModuleId(module_id))?;
            let json = encode_module_bundle_json(&bundle, true)?;
            fs::write(&output_file, json)?;
            println!(
                "Exported '{}' with {} module(s) to {}",
                bundle.entry_module.0,
                bundle.modules.len(),
                output_file.display()
            );
        }
        Commands::ImportModule {
            project_file,
            bundle_file,
            overwrite,
        } => {
            let proj_content = fs::read_to_string(&project_file)?;
            let mut project = decode_project_json(&proj_content)?;
            let bundle_content = fs::read_to_string(&bundle_file)?;
            let bundle = decode_module_bundle_json(&bundle_content)?;
            let imported = import_module_bundle(&mut project, bundle, overwrite)?;
            let out_json = encode_project_json(&project, true)?;
            fs::write(&project_file, out_json)?;
            println!("Imported {} module(s): {:?}", imported.len(), imported);
        }
    }
    Ok(())
}
