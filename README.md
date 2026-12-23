# Unbound

Pure-local, full-duplex voice & vision desktop agent for macOS Apple Silicon — fast, accurate, and completely unbound from the cloud.

Unbound 是一个专为 **macOS Apple Silicon（基准硬件：M2 Max · 64GB 统一内存 · 400 GB/s 带宽）** 设计的纯本地、全双工语音与视觉桌面智能体。主体采用 **Pure Rust（Cargo Workspace + GPUI + `objc2`）**，通过双原生推理 Worker + Unix Domain Socket / 共享内存零拷贝协议实现低延迟操控与人类优先抢占。

## 核心设计亮点

- **三层执行阶梯（L0 → L1 → L2）**：
  - **L0（`0ms` 本地条件反射路由）**：停止、撤销、滚动、打开应用等高频原子指令直接命中本地规则，零模型调用。
  - **L1（`~10ms` 语义树直操）**：优先读取 macOS `AXUIElement` Accessibility Tree（压缩短编号 `#id` + 自动脱敏密码框），直接调用 `AXPress` / `AXSetValue`。
  - **L2（视觉兜底）**：仅在 Canvas / Electron / 游戏 / 无语义标签图标场景下走 `ScreenCaptureKit` 连续流 + 帧差分 ROI 裁剪 + 本地 VLM Grounder。
- **双引擎常驻 + 独立 Worker 隔离（M2 Max 64GB 预算 ≤ 32 GB）**：
  - **System 1（实时全双工对话）**：`OpenBMB/llama.cpp-omni`（Metal）运行 `MiniCPM-o 4.5` (`Q4_K_M`，含 KV/编码器约 `9.0 GB`)。
  - **System 2（高精度规划与 GUI 定位）**：Apple MLX 原生后端运行 30B–35B 级 MoE（如 `Qwen3-VL-30B-A3B` 4-bit，约 `21.0 GB`），预留自研 Rust + Metal 引擎直连接口。
  - 合计常驻约 **`30.0 GB`**，严格低于 macOS ~48 GB GPU wired 上限，留足 `34.0 GB` 给系统与日常应用，避免 SSD 换页。
- **人类优先抢占 & 安全门**：
  - 键鼠注入带自定义 `CGEventSourceUserData` 标签，被动 `CGEventTap` 检测到物理移动/按键或双击 `Esc`（400ms 窗口）立即 `<10ms` 抢回控制权并切断 TTS。
  - 三级安全策略：`Allow` / `RequireConfirmation` / `HardBlock`（密码框、Secure Input、钥匙串/1Password、高危 Shell 命令硬拦截）。
- **实时音频无锁链路**：`rtrb` 无锁环形缓冲 + 原子 `BargeInController` 代际号（`generation`），支持 O(1) 打断清队列。

完整架构设计与性能调度策略见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## Workspace 目录结构

| Crate | 职责 |
| --- | --- |
| `crates/unbound-core` | 动作模型、L0 双语条件反射路由、安全策略门、会话状态机与 `CancellationToken`、双轨 GPU 调度器 |
| `crates/unbound-mac` | macOS 原生感知与操控抽象：`AXUIElement` 压缩快照、RGBA8 分块帧差分 ROI、人类抢占检测、点击穿透 `NSPanel` 覆层接口（`macos-native` 可选特性） |
| `crates/unbound-audio` | 全双工音频格式、原子 `BargeInController`、`rtrb` 无锁 PCM 环形缓冲、macOS `VoiceProcessingIO` 硬件 AEC 脚手架（`macos-native` 可选特性） |
| `crates/unbound-infer` | M2 Max 64GB 内存预算校验、长度前缀 UDS 控制帧 + SHM 槽位协议、`DuplexOmniBackend` / `PlannerVlmBackend` trait、Worker 指数退避重启策略 |
| `crates/unbound-ui` | 延迟遥测与原生浮条 `UiSnapshot` 视图模型（`gpui-ui` 可选特性接入 GPUI） |
| `crates/unbound-cli` | `unbound` 命令行诊断与演示工具（`doctor` / `budget` / `demo-reflex`） |

## 快速开始

> 默认特征集不强绑定 macOS FFI crate，因此在 **Linux 与 macOS M2 Max** 上均可直接零配置编译与运行单元测试；在 macOS 上可通过 `--features` 按需启用 `macos-native` 与 `gpui-ui`。

```bash
# 克隆到本地（macOS 推荐路径）
mkdir -p ~/code && git clone https://github.com/zh30/unbound.git ~/code/unbound
cd ~/code/unbound

# 运行全部单元测试
cargo test --workspace

# 运行 CLI 诊断、内存预算校验与 L0 条件反射演示
cargo run -p unbound-cli -- doctor
cargo run -p unbound-cli -- budget
cargo run -p unbound-cli -- demo-reflex "停"
cargo run -p unbound-cli -- demo-reflex "打开 Safari"
```

## License

MIT
