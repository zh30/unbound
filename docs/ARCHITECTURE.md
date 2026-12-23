# Unbound 架构设计文档（M2 Max 64GB 基准版）

> **定位**：纯本地、全双工语音与视觉桌面智能体（macOS Apple Silicon 原生，Pure Rust）。
> **目标**：零云端依赖、极低端到端延迟、高精度桌面操控、硬件级打断与人类绝对优先控制权。

---

## 1. 目标硬件基准与技术约束

| 维度 | 基准配置与硬约束 |
| --- | --- |
| **目标平台** | macOS（Apple Silicon 原生） |
| **主力测试机** | Apple M2 Max · **64 GB 统一内存** · **400 GB/s** 内存带宽 |
| **macOS GPU Wired 默认上限** | 约 **48 GB**（必须严格留出安全裕量，杜绝 SSD Swap） |
| **主体语言与 UI** | **Pure Rust**（Cargo Workspace、Edition 2024、`GPUI` + `objc2` 系列原生绑定） |
| **v1 语音模式** | 原生端到端全双工（边看、边听、边说、随时插话打断） |
| **推理部署形态** | 双原生推理 Worker 独立子进程 + Unix Domain Socket 控制面 + POSIX SHM / `IOSurface` 零拷贝数据面 |

---

## 2. 总体架构

```mermaid
flowchart TB
    subgraph IO["macOS 原生感知与交互层"]
        Mic["麦克风 / 扬声器 (CoreAudio VoiceProcessingIO 硬件 AEC)"]
        SCK["屏幕流 (ScreenCaptureKit SCStream -> IOSurface)"]
        AX["语义树 (AXUIElement Accessibility Tree)"]
        Tap["物理输入守卫 (被动 CGEventTap + 双击 Esc 急停)"]
        Inj["键鼠注入 (CGEvent + UNBOUND_EVENT_SOURCE_TAG)"]
        Overlay["透明标注覆层 (NSPanel 点击穿透 / SCContentFilter 剔除自身)"]
    end

    subgraph Core["Unbound 主进程 (Pure Rust)"]
        Audio["unbound-audio (rtrb 无锁环缓冲 + 原子 BargeInController)"]
        Mac["unbound-mac (AX 压缩脱敏 + 分块帧差分 ROI + 抢占检测)"]
        Reflex["L0 ReflexRouter (0ms 双语反射路由)"]
        Safety["SafetyGate (Allow / RequireConfirmation / HardBlock)"]
        FSM["SessionController (状态机 + CancellationToken)"]
        Sched["DualTrackScheduler (System 1 抢占 + System 2 分片 Prefill)"]
        UI["unbound-ui (GPUI 浮条 / 确认 HUD / 延迟剖析)"]
    end

    subgraph Workers["独立原生推理 Worker (崩溃隔离 + 零拷贝 SHM)"]
        S1["System 1: llama.cpp-omni (Metal) -> MiniCPM-o 4.5 Q4_K_M (~9.0 GB)"]
        S2["System 2: Apple MLX 原生后端 -> Qwen3-VL-30B-A3B 4-bit (~21.0 GB)"]
    end

    Mic <--> Audio
    SCK --> Mac
    AX --> Mac
    Tap --> Mac
    Audio <--> FSM
    Mac --> Reflex
    Mac --> FSM
    Reflex --> Safety
    FSM --> Sched
    Sched <-->|"UDS + POSIX SHM"| S1
    Sched <-->|"UDS + POSIX SHM / IOSurface"| S2
    S1 -->|"全双工语音流 / 意图"| Audio
    S1 -->|"工具提案"| Safety
    S2 -->|"多步规划 / 视觉坐标"| Safety
    Safety --> Inj
    Safety --> Overlay
    FSM --> UI
```

---

## 3. 三层执行阶梯（L0 / L1 / L2）

传统「截全屏 → 发给大模型 → 等几秒 → 点一下」循环慢且不准。Unbound 采用严格递增的执行阶梯：

| 层级 | 目标延迟 | 实现机制 | 典型场景 |
| --- | --- | --- | --- |
| **L0 · 条件反射** | `< 1 ms` | `ReflexRouter` 双语规则直出，完全绕过 LLM 与视觉模型 | `"停"` / `"别动"` / `"stop"`、`"撤销"` / `"undo"`、`"往下滚"` / `"scroll down"`、`"打开 Safari"` / `"open Finder"` |
| **L1 · 语义树直操** | `~10 ms` | `AXUIElement` 采集前台窗口可交互控件，压缩为短编号行（`#id [Role] "Title" @(cx,cy)`）并直调 `AXPress` / `AXSetValue`；`SecureTextField` 强制脱敏为 `[REDACTED]` | 原生 macOS 应用、菜单栏、表单、按钮、列表项 |
| **L2 · 视觉兜底** | `~150–600 ms` | 仅当 AX 树缺失或无语义标签时启用 `ScreenCaptureKit` 连续流 + 16x16 分块 `FrameDiffer` 计算脏区 ROI（画面未变则跳过 Prefill），交由本地 VLM Grounder 定位 | Electron、Canvas、Figma、游戏界面、纯图标工具栏 |

---

## 4. 原生全双工状态机与打断机制

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Listening: UserSpeechStart
    Listening --> Speculating: IntentDetected
    Listening --> Acting: ActionStarted
    Speculating --> Acting: ActionStarted
    Speculating --> AwaitingApproval: ApprovalRequired
    Acting --> AwaitingApproval: ApprovalRequired
    AwaitingApproval --> Acting: ApprovalGranted
    AwaitingApproval --> Idle: ApprovalDenied
    Acting --> Idle: ActionCompleted
    Listening --> Interrupted: HumanPreempt
    Speculating --> Interrupted: HumanPreempt
    Acting --> Interrupted: HumanPreempt
    AwaitingApproval --> Interrupted: HumanPreempt
    Interrupted --> Idle: Reset
    Interrupted --> Listening: UserSpeechStart
```

### 关键打断不变量

1. **硬件回声消除（AEC）**：macOS CoreAudio `kAudioUnitSubType_VoiceProcessingIO` 在系统音频栈完成回声消除与降噪，免耳机边播边听。
2. **O(1) 无锁 Barge-in**：`BargeInController` 维护 `AtomicU64` 代际号（`generation`）。打断瞬间原子自增代际号并清空 `rtrb` 播放环形缓冲，实时音频线程零分配、零锁直接丢弃过期 TTS 帧。
3. **全链路任务取消**：`SessionController::handle_event(HumanPreempt)` 立即触发当前 `tokio_util::sync::CancellationToken::cancel()`，中止在途推理与动作队列，并替换为新令牌供后续轮次使用。
4. **物理输入绝对优先**：`unbound-mac` 注入的所有合成事件均打上自定义 `CGEventSourceUserData` 标签（`UNBOUND_EVENT_SOURCE_TAG = 0x554E_424E_4401`）。被动 `CGEventTap` 过滤该标签后，任何真实鼠标移动、物理按键或 `400 ms` 内双击 `Esc` 均会在 `< 10 ms` 内触发 `HumanPreempt`。

---

## 5. M2 Max 64GB 内存与单 GPU 争抢调度预算

### 5.1 默认常驻模型池（合计 `30.0 GB`）

| 角色 | 引擎 | 默认模型与量化 | 权重 | KV / 编码器 | 合计常驻 | 参考吞吐（M2 Max） |
| --- | --- | --- | --- | --- | --- | --- |
| **System 1（实时全双工）** | `llama.cpp-omni`（Metal） | `MiniCPM-o 4.5` · `Q4_K_M` | `6.2 GB` | `2.8 GB` | **`9.0 GB`** | `~50 tok/s` |
| **System 2（规划 + GUI 定位）** | Apple MLX 原生后端（预留 Rust+Metal 直连口） | `Qwen3-VL-30B-A3B` · `4-bit MLX` | `17.5 GB` | `3.5 GB` | **`21.0 GB`** | `~60–70 tok/s` |
| **系统与日常 App 预留** | macOS / IDE / 浏览器 | — | — | — | **`34.0 GB`** | — |

- 安全常驻上限设定为 **`36.0 GB`**，远低于 M2 Max 64GB 的 macOS 默认 GPU wired 上限（约 `48.0 GB`），从机制上杜绝触发 SSD 换页。
- 选型优先 **30B–35B MoE（~3B 激活参数）** 而非 32B 稠密模型：充分利用 M2 Max `400 GB/s` 内存带宽，规避稠密大模型在解码和长上下文上的延迟劣势。
- 可通过 `cargo run -p unbound-cli -- budget` 随时校验自定义配置。

### 5.2 单 GPU 防抖 4 原则

Apple Silicon 只有一颗 GPU。若 System 2 一次性提交大尺寸图像长 Prefill（`500 ms+`），会阻塞 System 1 每 `80 ms` 一次的音频帧预算。

1. **双轨优先级抢占**：`DualTrackScheduler` 永远优先出队 `System1DuplexAudio`，其次才是 `System2ChunkedPrefill` 与 `BackgroundMaintenance`。
2. **Chunked Prefill 切片**：默认将超过 **`40 ms`** 的 System 2 Prefill 任务切分为多个时间片，允许 System 1 音频帧在片间准点插队。
3. **ROI 裁剪 + KV Prefix Cache**：帧差分无变化直接跳过推理；仅裁剪脏区像素送入 VLM，并复用系统提示与界面历史 Prefix Cache。
4. **ANE / CoreML 分流**：附加轻量检测（辅助 VAD、窗口分类、快速 OCR）优先走 Apple Neural Engine，不挤占 Metal GPU 带宽。

### 5.3 进程隔离与零拷贝 IPC 协议

- **为何必须独立 Worker 子进程**：`mlx-c` / Metal 异步 kernel 异常会直接 `abort` 宿主进程，无法通过 Rust `catch_unwind` 捕获。将 System 1 / System 2 隔离为子进程后，即便模型 OOM 或 kernel 超时，主进程与 `CGEventTap` 守卫仍保持存活，立刻交还键鼠控制权并由 `RestartPolicy` 按有界指数退避重启 Worker。
- **控制面**：Unix Domain Socket 上采用 **4 字节大端长度前缀 + JSON 载荷**（单帧硬上限 `16 MiB`），承载 `Ping`/`Pong`、`AudioChunkReady`、`ScreenRoiReady`、`AxSnapshot`、`BargeIn`、`ActionProposal`、`Error`。
- **数据面**：音频 PCM 与屏幕 ROI 像素帧写入 POSIX 共享内存槽位（`ShmSlotDescriptor { shm_name, offset_bytes, len_bytes, width, height, generation }`），控制面仅传递元数据句柄。

---

## 6. 两级安全门（Safety Gate）与隐私防护

| 决策级别 | 触发条件示例 | 运行行为 |
| --- | --- | --- |
| **`HardBlock`** | 在密码框（`target_is_password_field`）或 `SecureInput` 状态执行输入/按键；前台为密码管理器（`com.1password.*`、`com.apple.keychainaccess` 等）；破坏性 Shell 命令（`rm -rf`、`sudo`、`mkfs`、`dd if=`） | 立即拒绝执行并记录审计事件 |
| **`RequireConfirmation`** | `DeleteItem`、`SendMessage`、`ApprovePayment`、普通 `RunShell`、敏感上下文中的删除/发送快捷键 | 挂起为 `AwaitingApproval`，在点击穿透覆层/GPUI HUD 弹出本地确认按钮，用户确认后继续 |
| **`Allow`** | `Stop`、`Undo`、`Scroll`、`OpenApp`、`FocusApp` 及受信任非敏感上下文内的常规点击/输入 | 直接派发执行 |

其他隐私措施：
- `AXTreeSnapshot` 序列化时自动将 `SecureTextField` 的 `value` 字段脱敏为 `[REDACTED]`。
- 屏幕标注覆层 `NSPanel` 设为 `ignoresMouseEvents = true`，并通过 `SCContentFilter` 从屏幕采集流中剔除自身窗口，避免 AI 自看自画产生反馈回路。

---

## 7. Cargo Workspace 模块边界与路线图

| Crate | 当前状态（M1） |
| --- | --- |
| `unbound-core` | 已实现动作类型、双语 L0 `ReflexRouter`、三级 `SafetyGate`、`SessionController` 状态机、`DualTrackScheduler` 及单元测试 |
| `unbound-mac` | 已实现 `AxTreeSnapshot` 压缩/脱敏、`FrameDiffer` ROI 计算、`HumanPreemptDetector`、`OverlayRenderer` 接口（macOS FFI 置于 `macos-native` 可选特性） |
| `unbound-audio` | 已实现 `AudioFormat`、`BargeInController`、`rtrb` 环形缓冲与 macOS `VoiceProcessingIO` 脚手架（`coreaudio-sys` 置于 `macos-native` 可选特性） |
| `unbound-infer` | 已实现 M2 Max 64GB `MemoryBudget` 校验、长度前缀 UDS/SHM 协议编解码、Backend trait 与 `RestartPolicy` |
| `unbound-ui` | 已实现 `LatencyTelemetry` 与 `UiSnapshot` 视图模型（`gpui` 置于 `gpui-ui` 可选特性） |
| `unbound-cli` | 已实现 `unbound doctor` / `unbound budget` / `unbound demo-reflex` |

### 里程碑规划（M1 → M4）

- **M1（当前）**：定稿 M2 Max 64GB 架构文档 + 跨平台可测 Pure Rust Cargo Workspace 核心骨架。
- **M2（macOS 真机接通）**：启用 `macos-native`，实装 `AXUIElement` / `ScreenCaptureKit` / `CGEvent` / `CGEventTap` / 点击穿透 `NSPanel`，接入 MLX 原生 System 2 Worker 闭环。
- **M3（全双工实装）**：实装 `VoiceProcessingIO` 硬件 AEC 与 `llama.cpp-omni`（`MiniCPM-o 4.5`）Worker，打通投机执行与 Barge-in。
- **M4（原生 UI 与打磨）**：启用 `gpui-ui` 落地浮条、声波状态球、本地确认 HUD、敏感窗口隐私遮罩与端到端延迟剖析面板。

### macOS 真机所需 TCC 权限

在 M2 Max 上运行原生操控与全双工语音时，需在「系统设置 → 隐私与安全性」授予以下权限：
1. **辅助功能（Accessibility）**：读取 `AXUIElement` 语义树并执行 `AXPress` / `AXSetValue`。
2. **屏幕录制（Screen Recording）**：`ScreenCaptureKit` 零拷贝采集桌面帧。
3. **麦克风（Microphone）**：`VoiceProcessingIO` 全双工音频采集。
4. **输入监控（Input Monitoring）**：被动 `CGEventTap` 监测物理鼠标/键盘与双击 `Esc` 急停。
