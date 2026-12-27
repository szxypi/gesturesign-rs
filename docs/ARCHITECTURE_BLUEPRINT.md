# GestureSign V2 -> Safe Rust + GPUI Architectural Blueprint

## 1. Codebase Audit, Legacy Census & Latent Bugs Discovered

### Automated Baseline Census (C# Production Modules, excluding `tests/`, `installer/`, `tools/`)
- **Files**: 384 `.cs` files
- **Code LOC**: 55,952 | **Comment LOC**: 5,514 (**9.9%** comment density)
- **Max File LOC**: 7,258 (`GestureSign.WinUI/MainWindow.xaml.cs`) | **Avg File LOC**: 160 | **<= 400 LOC compliance**: 92.7%
- **Max Nesting Depth**: 12 | **Avg Function Length**: 8 LOC
- **Memory / State / Interop Hazards**: 3,286 (`AllowUnsafeBlocks`, `Marshal`, `IntPtr`, `DllImport`/`LibraryImport`, mutable static globals)
- **Legacy Baseline Benchmark (.NET 9 Release isolated core kernel, 2,000 iterations x 86 templates from `Defaults/Gestures.gest` + 100-seed TipTap & IntentFeatures)**:
  - Wall-clock runtime: **140.21 ms**
  - Peak RSS: **45.80 MB**

### Latent Bugs & Architectural Hazards Discovered
1. **Zero-Length Segment `NaN` Propagation** (`GestureSign.PointPatterns/PointPatternMath.cs:54`): When consecutive points are identical and `desiredSegmentLength == 0`, `(0.0) * (1.0 / 0.0)` produces `NaN`, poisoning angular margins and match scores.
2. **Unchecked Empty Stroke / Zero Segments** (`GestureSign.PointPatterns/PointPatternMath.cs:14-26`): `Points[0]` indexes unconditionally on empty strokes and `GetPointArrayLength(Points) / Segments` divides by zero when `Segments <= 0`.
3. **Float32 `PointF` Truncation Drift** (`GestureSign.PointPatterns/PointPatternMath.cs:62-82`): Truncating interpolated coordinates to `float` (`PointF`) introduces rounding drift that can produce fewer than `Segments` points, skewing `aDeltas.Average()`.
4. **Nullable Reference Hazards** (`GestureSign.PointPatterns/PointPatternAnalyzer.cs:47-56`): Passing uninitialized `PointPatternSet` or null strokes causes `NullReferenceException` (reflected in CS8618/CS8625 compiler warnings).
5. **Global Mutable State & Mutex Contention** (`GestureSign.Common/Configuration/AppConfig.cs:17-53`): Static `_settingCache` dictionary and reload flags across UI/daemon threads risk cross-thread races and `TimeoutException` stalls.
6. **Hot-Loop Heap Allocations** (`GestureSign.Common/Gestures/GestureManager.cs:414-428`): Each match pass allocates `List<PointF>`, `List<double>`, `double[]`, and LINQ enumerators per candidate template instead of contiguous SoA precomputed angle tables.
7. **Monolithic UI Partial Class** (`GestureSign.WinUI/MainWindow.xaml.cs`): 7,258 LOC in a single partial file (21,311 LOC across `GestureSign.WinUI`) creates tight coupling between WinRT lifecycle and business logic.
8. **WebView2 PieMenu Overhead** (`GestureSign.PieMenu/WebMenuWindow.cs`): Hosting a browser process for a radial menu adds startup latency and RAM overhead compared to native GPU rendering in GPUI.

---

## 2. Target Safe Rust Architecture & Module Graph

Workspace root: `/home/scottio/projects/gesturesign-rs` (targeting Windows 11 `x86_64-pc-windows-msvc` natively via GPUI + DirectX 11, with pure logic crates testable on both Linux and Windows).

- `crates/gs-core` (`#![forbid(unsafe_code)]`) — Domain models, SoA pattern engine, TipTap/Edge recognizers, Intent ML trainer/scorer, PieMenu layout/model, Config/Serde.
- `crates/gs-i18n` (`#![forbid(unsafe_code)]`) — 90-locale UI translation catalog, fallback resolver, RTL metadata.
- `crates/gs-plugins` (`#![forbid(unsafe_code)]`) — Strongly-typed command catalog, condition parser, script launcher, and action execution abstraction.
- `crates/gs-win32` (Isolated FFI boundary, minimal documented `unsafe`) — Win32 RawInput HID (TouchPad/TouchScreen/Pen), `WH_MOUSE_LL`, `SendInput`, Window/Process matching, CoreAudio Volume, Monitor Brightness, Tray icon, Overlay window, Named Pipe IPC.
- `crates/gs-daemon` (`#![forbid(unsafe_code)]`) — Input translation state machine, capture watchdog, edge-click gate, gesture hint layout, IPC server, tray orchestration.
- `crates/gs-ui` (`#![forbid(unsafe_code)]`) — GPUI Desktop Control Panel (9 pages + global search + Xbox big-screen mode + Light/Dark/HighContrast + RTL) and native GPUI 120fps Radial Pie Menu overlay & interactive stroke canvas.

### Legacy-to-Rust Mapping Table

| Legacy File & Symbol (C#) | Target Rust Crate & Module | Transformation & LOC Target |
| :--- | :--- | :--- |
| `GestureSign.PointPatterns/*` | `gs-core::point_pattern` | SoA `TemplateBank`, `f64` precision, zero-alloc scratch workspace, `#![forbid(unsafe_code)]`, `<= 400` LOC |
| `GestureSign.Common/Gestures/*` | `gs-core::gesture` | Multi-stage gesture stack, directional retrace/extent checks, `.gest` JSON compat, `<= 400` LOC |
| `GestureSign.Common/Applications/*` | `gs-core::app` | Typed `AppTarget` (`Global`/`User`/`Ignored`), `Action`, `Command`, `.gsa` JSON compat, `<= 400` LOC |
| `GestureSign.Foundation/TouchPadTipTapRecognizer.cs` | `gs-core::tiptap` | Deterministic state machine + 4-edge click/swipe recognizer, `<= 300` LOC |
| `GestureSign.Foundation/Intent/*`, `IntentLearning/*` | `gs-core::intent` | 16-feature extractor, session-split L2 logistic trainer, model validator, `<= 400` LOC |
| `GestureSign.PieMenu/*` | `gs-core::piemenu` + `gs-ui::widgets::pie_overlay` | Kando-compatible `PieLayout::arrange` + native GPUI radial wedge renderer (no WebView2), `<= 400` LOC |
| `GestureSign.Common/Configuration/*`, `Shared/*` | `gs-core::config` | Lock-safe `AppConfig`, atomic write-temp-rename persistence, OneDrive sync, `<= 400` LOC |
| `GestureSign.CorePlugins/*`, `ExtraPlugins/*` | `gs-plugins::*` | Typed `PluginCommand` enum + `PlatformActuator` trait, `<= 400` LOC |
| `GestureSign.Daemon/*` | `gs-daemon` + `gs-win32` | Safe state machine (`gs-daemon`) decoupled from Win32 raw input/hooks (`gs-win32`), `<= 400` LOC/file |
| `GestureSign.WinUI/*` | `gs-ui` + `gs-i18n` | Modular GPUI views per page + interactive canvas + 90-locale support, `<= 400` LOC/file |

---

## 3. API Ergonomics & Call-Site Modernization

**Before (C# `PointPatternAnalyzer.cs`)**:
```csharp
var analyzer = new PointPatternAnalyzer(patternSets, 100);
PointPatternMatchResult[] results = analyzer.GetPointPatternMatchResults(points);
double best = results.OrderByDescending(r => r.Probability).First().Probability;
```

**After (Safe Rust `gs-core`)**:
```rust
let mut workspace = MatchWorkspace::new(precision);
let best = template_bank.match_best(&captured_strokes, &mut workspace)?;
```
Eliminates per-call `List`/`double[]` heap allocations, surfaces empty/invalid strokes via `Result`, and exposes contiguous SoA angle slabs for LLVM auto-vectorization.

---

## 4. Test Harness, Property Fuzzing & Parity Strategy

- **Unit & Doc Tests**: Every public module in `gs-core`, `gs-i18n`, `gs-plugins`, and `gs-daemon` includes runnable `rustdoc` examples and unit tests (`cargo test --workspace`).
- **Property-Based Fuzzing (`proptest`)**: Verify invariants on arbitrary stroke lengths, coincident points, rotation invariance, `TipTap` stale/multi-contact recovery, `PieLayout` angle normalization, and `IntentFeatures` finiteness.
- **A/B Differential Parity**: Compare `gs-core` outputs directly against `tests/fixtures/golden_parity.json` (100 deterministic seeds from Windows `.NET 9`) for `maxProb`, `sumProb`, `bestName`, `TemplateTurnEvidence::turn`, `TipTap` state outputs, and all 16 `IntentFeatures` within `1e-5` (`f32` cast boundary in `PointF`/`float[]`).

---

## 5. 4-Stage Benchmarking & PGO Pipeline Plan

1. **`legacy_baseline`**: 140.21 ms / 45.80 MB RSS (measured on Windows .NET 9 Release).
2. **`safe_rust`**: Idiomatic Safe Rust translation (`opt-level = 3`).
3. **`soa_simd`**: Contiguous SoA `TemplateBank` (`Vec<f64>` packed `(Precision - 1)` angles per template) + reusable `MatchWorkspace` scratch buffer + zero hot-loop allocations.
4. **`pgo_lto`**: Instrumented `-Cprofile-generate` workload -> `llvm-profdata merge` -> `-Cprofile-use` + `lto = "fat"` + `codegen-units = 1` (verified on both Linux core benchmark and Windows `x86_64-pc-windows-msvc` release build).

---

## 6. Phased Execution Roadmap

1. Configure Cargo workspace + Windows `x86_64-pc-windows-msvc` GPUI cross-compilation pipeline (`gs-core`, `gs-i18n`, `gs-plugins`, `gs-win32`, `gs-daemon`, `gs-ui`).
2. Implement `gs-core`, `gs-i18n`, and `gs-plugins` with `#![forbid(unsafe_code)]`, `<= 400` LOC/file, full `rustdoc`, unit tests, and `proptest`.
3. Run Verification Crucible (`test_heal` bucket) and 100-seed A/B Differential Parity (`parity` bucket).
4. Implement `gs-win32`, `gs-daemon`, and full `gs-ui` GPUI desktop application + native radial Pie Menu + overlay trail/hint renderer; cross-compile and verify Windows 11 binaries.
5. Polish and optimize every feature individually (gestures, TipTap/edge, radial menu, intent learning, options/tray/daemon), run LLVM PGO + benchmarks, scan final codebase, and render `migration_infographic.html`.
