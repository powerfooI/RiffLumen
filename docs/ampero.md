# Ampero II Stomp

识别到 8 通道 Ampero II Stomp 时，程序优先选用这台设备，预选输入 CH 07（左口干声）和输出 CH 01–02（默认耳机及主输出）。琴接右口时，按一次 `C` 切到 CH 08。CH 01–02 作为输入时取自设备的 A 效果链。

按 `M` 后若耳机中仍有电吉他声，请检查硬件监听和其他音频软件。要单独听 RiffLumen，可以在设备上按以下步骤设置。

1. 确认 `GLOBAL → USB Audio → OUTPUT SOURCE` 为 `USB OUT 1/2`。
2. 在 `GLOBAL → I/O → OUTPUT SOURCE` 选择 `USB Only`。此项也影响主输出，脱离电脑演奏时可恢复 `Normal`。设备自身的旁通会连 USB 音频一起旁通。

详见 [Hotone 官方手册第 60–63 页](https://res.hotoneaudio.com/prod/support/Ampero%20II%20Stomp_Online%20Manual_EN_Firmware%20V2.5.0.1785405982280.pdf#page=63)。软件只选择应用内的音频通道，不修改硬件设置。

## STRIKE 音色

按 `5` 切换到 STRIKE，按 `X` 查看八个模块。独立版无需 Ampero、NAM 或外部 IR。

```sh
cargo run --release -- --strike
cargo run --release -- --strike --render dry.wav strike.wav --stereo
cargo run --release -- --strike --nam head.nam --ir cabinet.wav
```

本版按本地 Ampero II Stomp V2.4.0 和 V2.4.1 出厂 A00-1「Ampero Strikes!」的模块顺序、开关和旋钮值重建，两份预设数据一致。硬件把串联路径折到第二行。RiffLumen 的 B 路是并联，故此处让 B 留空，A 的输出直接进入 POST。

| 原槽位 | RiffLumen 模块 | 默认设置 |
| --- | --- | --- |
| A1 | Custom Gate | 内部检测，Threshold 35、Attack 25、Release 60 |
| A2 | Magic Wah | **关闭**，Range 50、Q 50、Volume 50、Position 100 |
| A3 | Green Drive | **开启**，Gain 0、Tone 80、Volume 60。最小增益时仍收紧低频、推高中频 |
| A4 | Brit 2204 | Gain 50、Presence 60、Master 50、Bass 50、Middle 30、Treble 50 |
| A5 | V30 4x12 | Volume 50，低切和高切均关闭 |
| A6 | Volume | 100，在空间效果之前控制音量 |
| B1 → POST 1 | Dual Delay | 120 BPM，左右反馈 30 / 40，双向交叉反馈各 10，低切 400 Hz、高切 10 kHz，Mix 13、Level 50 |
| B2 → POST 2 | Concert | 预延迟 60 ms、Decay 45、Low Damp 75、Hi Damp 50、Mod 50、Mix 18 |

双延迟按编辑器的同步分拍编号推算为左四分音符、右附点八分音符。默认分别是 500 ms、375 ms。改变 Dual Delay 的 Tempo 可同步改变两边的时间，练习页节拍器的速度独立。关闭延迟或混响时尾音随旁通淡出。

主面板 `DRIVE` 控制箱头 Gain，`TONE` 控制 Green Drive 的 Tone。`AMBI` 显示延迟 Mix，旋转时按 13 比 18 联动混响 Mix。按 `E` 一起开关这两项，按 `B` 对比干声。在 `X` 页可单独编辑各模块。

### 与原机的差别

原机使用 Marshell 800 和 Dizzle 4x12 B。按编辑器枚举推断，麦克风为 Con 87，位置为 Center。RiffLumen 使用自行实现的英式 2204 风格箱头和合成的 V30 4×12 箱体响应，两个切频边界值 19 和 20001 按关闭处理。旋钮曲线、失真和空间算法均为近似，尚未用同一条干声在硬件上重放并校准。内置预设电平补偿为 +3 dB，切换预设保留监听总音量。

可用 `--nam` 单独替换箱头，建议用不含箱体的模型。`--ir` 单独替换箱体，按音色库的规则设置初始电平。两个参数可以同时使用。加载自带箱体的 NAM 时，在效果链关闭 V30 4x12，避免重复滤波。

### 用同一段干声对比

使用 48 kHz 单声道电吉他干声，峰值约 −12 dBFS，缓冲 128 帧，输入和总增益均为 0 dB。若留有旧版导出的 STRIKE JSON，可用当前版本加载。旧的 British 800、Tone、Tape Echo 和 Room 仍保留原处理方式。

```sh
cargo run --release -- --preset old-strike.json --buffer 128 --render dry.wav old.wav --stereo
cargo run --release -- --strike --buffer 128 --render dry.wav new.wav --stereo
```

在录音软件中对齐两个文件，选取相同的演奏片段，调整播放增益使综合响度一致。先比较闷音的低频和单音起音，再听停弦后左右声道的回声与混响。
