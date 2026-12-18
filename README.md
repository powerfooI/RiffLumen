# RiffLumen

A Rust guitar and bass multi-effects processor with a keyboard-first terminal interface, a reusable DSP library, offline WAV rendering and headless CLAP, VST3 and AUv2 plug-ins.

RiffLumen 是一款开源的电吉他和贝斯综合效果器。接上声卡，直接使用十个内置预设，或加载自己的 NAM 模型和箱体 IR。效果链、预设和音频处理都能独立于终端运行。

[操作手册](docs/manual.md) · [Ampero II Stomp](docs/ampero.md) · [插件](docs/plugins.md) · [开发架构](docs/architecture.md) · [贡献指南](CONTRIBUTING.md)

## 第一次使用

安装 Rust 和本机编译工具。仓库通过 rustup 选择 Rust 1.98。macOS 需要 Xcode 命令行工具，Debian / Ubuntu 需要 pkg-config 和 libasound2-dev，Windows 使用 MSVC 工具链。

```sh
cargo build --release --locked
cargo run --release --locked -- --list
cargo run --release --locked
```

1. 启动时监听关闭，MASTER 默认为 0 dB。开启监听前先调低耳机或音箱音量。需要沿用旧版音量时可用 `cargo run --release -- --gain -18`。终端建议至少 100 × 30，较小窗口自动切换精简视图。
2. 确认 IN 接收吉他干声，OUT 指向耳机。Ampero II Stomp 默认选 CH 07 和 CH 01–02。macOS 首次使用时可能提示授权终端访问音频输入。
3. 按空格开启监听，按 5 试 STRIKE，按 B 对比干声。用加减键逐步调整总音量。若耳机同时听到两把琴，先看[硬件直通设置](docs/ampero.md)。
4. 按 X 编辑效果链，按 S 保存。按 J 进入练习页，按 R 录音，再按 R 结束。练习页按 Y 用同一段干声试听其他预设。
5. 按 ? 看帮助，Esc 返回主面板，Q 退出。演奏途中可以切换预设、模型、设备和通道。

## 可用的处理路径

```text
                 ┌─ A  Gate → Drive → Amp → Cab ──┐
IN → Input gain ─┤                                 ├─ Mix → POST → Level
                 └─ B  Comp → EQ → Pan ───────────┘         Delay → Room
```

A 和 B 支持独立编排。B 为空时仅经过 A。POST 处理混合结果。监听时在录音取样点后混入伴奏和节拍器，再经过总音量与立体声联动限幅。

| 场景 | 用法 |
| --- | --- |
| 演奏 | 1–9、0 选出厂音色。F2–F5 选用户槽位。M 静音。G 校准 |
| 调音色 | X 进入效果板。从下方阵列拖入模块，或在 A、B、POST 间拖动卡片。Tab 选参数，左右键或滚轮调整 |
| 加载和保存 | L 浏览本地音色库，/ 搜索。S 保存，Tab 改为插件用户槽位 |
| 练习 | T 调音。J 选择速度和移调。K 节拍。H 打拍。A、B 选循环区间 |
| 录音 | R 同时写出单声道干声、立体声效果声。伴奏、节拍器和监听音量不写入录音 |
| MIDI | --midi-list 列出输入，--midi 0 连接。X 选中模块，Z 学习 CC，Shift+Z 学习开关 |

## 命令行

```sh
cargo run --release -- --catalog
cargo run --release -- --strike
cargo run --release -- --inspect-ir cab.wav
cargo run --release -- --nam amp.nam --ir cab.wav
cargo run --release -- --factory 7 --export-preset glass.json
cargo run --release -- --preset glass.json --render dry.wav glass.wav --stereo --gain -12
cargo run --release -- --track backing.mp3 --buffer 256
cargo run --release -- --preset glass.json --pack GlassRig
cargo run --release -- --import GlassRig
```

按 X 可调整 [NAM 引擎、IR 长度与去重](docs/manual.md#nam-与箱体处理)。执行 `--help` 查看完整选项。普通运行只构建终端程序。运行 python3 tools/bundle.py 在 target/bundles 下生成插件，不安装到系统目录。详见[插件说明](docs/plugins.md)。

## 项目状态

0.2 系列面向本地演奏和录音。使用自己的模型、IR 和伴奏，无需登录。当前提供 TUI 和宿主参数面板，尚无独立桌面 GUI、Tone3000 在线搜索和社区上传。内置音色均为独立实现，[STRIKE](docs/ampero.md#strike-音色) 按出厂 A00-1 的八个模块重建，包含独立的过载、箱头、箱体、立体声双延迟和音乐厅混响。音色尚未通过 Ampero 硬件录音校准。

代码采用 [MIT 许可证](LICENSE)。第三方库沿用各自的许可，模型、IR、音频文件由用户自行提供。参见[依赖与分发说明](docs/dependencies.md)。
