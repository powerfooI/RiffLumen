# 在 DAW 中使用 RiffLumen

插件复用 Rust 音频库，参数界面由宿主提供。日常构建终端程序无需编译插件。

## 打包

在仓库根目录运行。需要 Python 3、Rust 工具链及平台的原生构建工具。macOS 还需要 Xcode 命令行工具来构建 AUv2 包装层和进行本地签名。

```sh
python3 tools/bundle.py
```

结果位于 Cargo 目标目录的 bundles 下。脚本不会安装插件。macOS 生成当前 CPU 架构的三个本地签名包，Linux 和 Windows 生成 CLAP 和 VST3。macOS 的本地签名不含开发者证书或公证。

| 格式 | macOS 上的用户插件目录 |
| --- | --- |
| RiffLumen.component | ~/Library/Audio/Plug-Ins/Components |
| RiffLumen.vst3 | ~/Library/Audio/Plug-Ins/VST3 |
| RiffLumen.clap | ~/Library/Audio/Plug-Ins/CLAP |

如需安装，复制整个包至宿主扫描的目录，重新扫描后在单声道或立体声轨道上插入 RiffLumen。只使用宿主的监听链时，关闭终端监听以避免重复。插件不自行打开声卡。

## 参数和预设

- Rig 的 1 到 10 是出厂预设。11 到 14 对应 User 1 到 User 4。
- Input 调整进板前的信号。Tone、Delay 和 Room 位于预设之后，默认中性。Mix 混合原音与效果，Output 是插件输出电平，默认 −6 dB。Bypass 保持延迟对齐。
- TUI 中按 S，Tab 选择 User 槽位，Enter 保存。在宿主里重新实例化插件以载入更新。TUI 的 F2 到 F5 也读取相同文件。
- 默认共享目录是用户数据目录下 rifflumen/plugin。宿主需要能访问槽位和外部模型。自定义路径请为两个进程设置相同的 RIFFLUMEN_HOME。单次命令行的 --home 不会改变其他应用的环境。
- 插件在激活时准备效果链。缺失槽位使用直通板，存在但无法加载时还会向宿主的标准错误流报告。宿主工程保存参数与槽位编号，当前不会把 JSON、NAM、IR 嵌入工程。归档项目时保留这些文件，避免后续覆盖改变历史工程。
- 处理按 64 帧分块，向宿主报告 64 帧固定延迟。支持单进单出和双进双出。宿主传入其他长度时由适配层累积。采样率支持 32–192 kHz，NAM 必须匹配工程。插件不使用独立程序的监听限幅，导出前检查工程电平。
