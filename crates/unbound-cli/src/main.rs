use clap::{Parser, Subcommand};
use unbound_audio::AudioFormat;
use unbound_core::{ActionContext, ReflexRouter, SafetyGate};
use unbound_infer::MemoryBudget;
use unbound_mac::UNBOUND_EVENT_SOURCE_TAG;

#[derive(Debug, Parser)]
#[command(
    name = "unbound",
    version,
    about = "Pure-local, full-duplex voice & vision desktop agent for macOS Apple Silicon."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect host environment, target architecture, and required macOS TCC permissions.
    Doctor,
    /// Print and validate the resident M2 Max 64GB model memory budget.
    Budget,
    /// Test the L0 deterministic reflex router and safety gate on an utterance.
    DemoReflex {
        /// Utterance or command text to route (e.g. "停" or "打开 Safari").
        text: String,
    },
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Doctor => run_doctor(),
        Commands::Budget => run_budget(),
        Commands::DemoReflex { text } => run_demo_reflex(&text),
    }
}

fn run_doctor() {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let is_apple_silicon = os == "macos" && arch == "aarch64";
    let audio_16k = AudioFormat::duplex_16k_20ms();
    let audio_24k = AudioFormat::duplex_24k_80ms();

    println!("Unbound Doctor");
    println!("  OS / Arch           : {os} / {arch}");
    println!(
        "  Apple Silicon Host  : {}",
        if is_apple_silicon {
            "yes (ready for M2/M3/M4/M5 Metal + macos-native bring-up)"
        } else {
            "no (cross-platform core/protocol test mode)"
        }
    );
    println!("  Synthetic Event Tag : 0x{UNBOUND_EVENT_SOURCE_TAG:X}");
    println!(
        "  Duplex Audio Frames : {} Hz/{} ms ({} samples) | {} Hz/{} ms ({} samples)",
        audio_16k.sample_rate_hz,
        audio_16k.frame_duration_ms,
        audio_16k.samples_per_frame(),
        audio_24k.sample_rate_hz,
        audio_24k.frame_duration_ms,
        audio_24k.samples_per_frame()
    );
    println!();
    println!("Required macOS TCC permissions (for M2/M3 live bring-up):");
    println!("  1. Accessibility     - AXUIElement tree read & direct AXPress/AXSetValue");
    println!("  2. Screen Recording  - ScreenCaptureKit zero-copy SCStream ROI capture");
    println!("  3. Microphone        - CoreAudio VoiceProcessingIO hardware AEC");
    println!("  4. Input Monitoring  - Passive CGEventTap human preemption & double-Esc stop");
}

fn run_budget() {
    let budget = MemoryBudget::m2_max_64gb_default();
    let hw = &budget.hardware;

    println!(
        "Memory Budget: {} ({:.0} GB unified, {:.0} GB/s bandwidth)",
        hw.chip, hw.unified_memory_gb, hw.bandwidth_gbps
    );
    println!(
        "Limits       : safe resident cap {:.1} GB | macOS GPU wired limit {:.1} GB",
        hw.safe_resident_cap_gb, hw.macos_wired_limit_gb
    );
    println!();
    for alloc in &budget.allocations {
        println!(
            "  - {}\n      model : {} ({})\n      engine: {}\n      memory: {:.1} GB weights + {:.1} GB KV/enc = {:.1} GB",
            alloc.role,
            alloc.model_id,
            alloc.quantization,
            alloc.engine,
            alloc.weights_gb,
            alloc.kv_cache_gb,
            alloc.total_gb()
        );
    }
    println!();
    match budget.validate() {
        Ok(report) => {
            println!("Status       : OK (swap-free margin intact)");
            println!("Total Model  : {:.1} GB", report.total_resident_gb);
            println!("Cap Headroom : {:.1} GB", report.safe_cap_headroom_gb);
            println!("OS Headroom  : {:.1} GB", report.system_headroom_gb);
            println!("Wired Margin : {:.1} GB", report.wired_limit_headroom_gb);
        }
        Err(err) => {
            eprintln!("Status       : INVALID ({err})");
            std::process::exit(1);
        }
    }
}

fn run_demo_reflex(text: &str) {
    let router = ReflexRouter::new();
    let gate = SafetyGate::default();
    let ctx = ActionContext::default();

    println!("Input : {text:?}");
    match router.route(text) {
        Some(matched) => {
            let decision = gate.evaluate(&matched.action, &ctx);
            println!("Tier  : {:?}", matched.tier);
            println!("Rule  : {}", matched.rule);
            println!("Action: {:?}", matched.action);
            println!("Safety: {decision:?}");
        }
        None => {
            println!("Tier  : MISS -> escalate to L1 (AXUIElement) / L2 (ScreenCaptureKit + VLM)");
        }
    }
}
