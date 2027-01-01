# Changelog / 更新日志

All notable changes to ViewRS are documented in this file.

## [Unreleased]

### 体验与交互优化
- **`1:1` 按钮与无边框贴图拆分（#88）**：工具栏 `1:1` 按钮、底栏缩放百分比与鼠标中键「1:1 切换」只在 **1:1 / 适应窗口** 之间切换，不再进入无边框贴图；无边框贴图改为工具栏独立按钮（窄窗口自动隐藏，右键菜单与快捷键 `3` 不变）

## [v0.3.1] - 2027-01-01

### 新功能
- **俄语界面本地化（ru-RU）（#78、closes #69）**：感谢 @davidmz 重构基于键值的 5 语言字典（`src/i18n/`）并贡献完整俄语翻译（#77、#78）
- **右键「设为壁纸」二级菜单（#75）**：支持直接将当前图片设为 **桌面壁纸** 或 **锁屏壁纸**（Windows 支持桌面与锁屏，macOS / Linux 支持桌面，非原生格式自动转码 PNG）；优化子菜单悬停过渡与动态高度防裁切
- **界面文字大小配置（#54）**：`设置 → 外观与显示` 新增 **小 / 中 / 大** 三档文字大小（默认中），同步调整相关控件与提示偏移避免挤压遮挡
- **默认打开缩放模式配置（#84）**：`设置 → 浏览与播放` 新增默认图片缩放选项（如适应窗口 / 原始比例等）及自适应标签布局
- **水平 / 垂直翻转（#68）**：支持通过 `Shift+H` / `Shift+V` 与右键菜单直接水平或垂直翻转当前视图
- **OCR 交互与连续识图配置（#70）**：支持斜向文字高对比度贴合框选与方向键 / `Shift` 连续框选；`设置` 新增连续识图开关（默认切图自动退出单点识图）
- **XMP / IPTC AI 溯源兜底识别**：在 C2PA 与国标 AIGC 解析之外补充 XMP `DigitalSourceType`、`photoshop:Credit`（含 `Made with Google AI`）与二进制 IPTC-IIM Credit 兜底解析
- **图片详情面板增强（#66）**：新增真实文件格式检测、色彩位深与色彩空间、修改时间、更多 EXIF 参数及可折叠详情分组
- **编辑裁剪 8 向控制柄与打印分页优化**：裁剪框支持 8 方向自由拖拽调整与更顺滑的背景拖动；打印自定义页码选择器移至右侧独立面板

### 体验与交互优化
- **`Cmd/Ctrl+W` 回到启动页（#74）**：查看图片时按 `Cmd/Ctrl+W` 先关闭当前图片回到启动/拖放页面，空页面再关闭窗口
- **重命名输入框鼠标选字与光标定位（#80）**：改为像素级文本测量，支持点击定位光标、鼠标拖拽选字（含越界自动滚动选择）、`Shift` 点击选区、双击选词与三击全选
- **弹窗回车确认与输入法保护（#72）**：重命名、打印、导出弹窗支持主键盘 `Enter` 与小键盘 `NumpadEnter` 确认，并增加中文/日文输入法组字态防误触保护
- **窄窗口标题栏与启动速度优化（#68）**：顶栏保留 64px 可拖动空白区域并在窄窗自动收起低频按钮，修复顶栏按钮无法点击问题；启动设置单次读取并后台预解码首图，减少启动转圈
- **超大图像渲染升级**：超大未压缩 TIFF 支持磁盘随机流式视口渲染（如 13 万像素宽古画）；36–128 MP 光栅图与超大 JPEG 新增 `2048×2048` 压缩二维瓦片网格（`>256 MiB` JPEG 支持 `BufReader` 流式 DCT 缩解，refs #11）；SVG 高倍缩放支持按需矢量重光栅化

### 修复与跨平台兼容
- **Linux Ubuntu 22.04 兼容性与原生标题栏修复（#82、#71、#83）**：Linux CI 与 Release 构建环境固定为 `ubuntu-22.04`（glibc 2.35）；请求客户端装饰（CSD）去除嵌套原生标题栏；恢复 `packaging/linux/package-deb.sh` 可执行权限
- **Windows 卸载清理与安装器对齐（#65）**：Inno Setup 与 MSI（WiX）统一在卸载时清理 `ViewRS.Image.*` 文件关联与右键菜单项，并对齐 43 种支持格式
- **冷启动 AVIF 死锁修复（#46）**：避免 Windows 冷启动打开 AVIF 时 WinRT STA 线程死锁
- **macOS 安装包瘦身**：8 组文档图标控制在 256px 无损 RGBA 并启用最高级别 DMG zlib 压缩
- **安全与性能加固**：强化有界文件读取、SVG/JXL/AVIF 像素预算、关联缓存校验与原子 I/O、剪贴板/编辑/导出离 UI 线程执行、EXIF/OCR 数值边界保护、FIFO 启动队列与删除后索引同步

## [v0.3.0] - 2026-12-30

### 里程碑新功能
- **原生 OCR 文字识别（#32）**：零外部模型依赖，直接调用系统原生引擎（Windows WinRT `OcrEngine` / macOS Apple Vision / Linux `tesseract`），按 `O` 或点击底栏图标进入识别模式，支持框选文字、双击选词、三击选行、空白处双击退出识别及单行/多行复制
- **24 种相机 RAW 内嵌预览（#53）**：支持 `.cr2` / `.cr3` / `.crw` / `.nef` / `.nrw` / `.arw` / `.sr2` / `.srf` / `.dng` / `.raf` / `.orf` / `.rw2` / `.pef` / `.srw` / `.x3f` / `.mrw` / `.erf` / `.kdc` / `.dcr` / `.iiq` / `.3fr` / `.rwl` / `.gpr` / `.raw`，零新增依赖秒开容器内最大内嵌 JPEG 预览图（自动排除无损 JPEG 传感器数据流），含容器方向纠偏、内嵌 EXIF 兜底读取与 Windows 资源管理器缩略图预览
- **系统原生 AVIF 解码（#46）**：Windows 走 WIC（配合免费 AV1 视频扩展）/ macOS 13+ 走 ImageIO，零 `unsafe` 零额外体积负担
- **超长图分段切片 + HiDPI 真 `1:1` + 放大锐化（#43）**：单边最高支持 `262,144px` 超长条漫/网页长截图（离屏 GPU 纹理即时回收）；高分屏 `1:1` 物理像素点对点显示；放大 `> 105%` 静止时启用后台 SIMD `CatmullRom` 视口锐化；超大未压缩 TIFF 流式跳行下采样与 JPEG DCT 缩解，大幅降低内存峰值
- **沉浸式全屏幻灯片（`F6`）与刷新（`F5`）（#41）**：`F6` 启动标准全屏纯黑背景幻灯片（自动隐藏工具栏、移动鼠标唤出极简控制胶囊）；`F5` / `Ctrl/Cmd+R` 重新扫描当前目录与重读图片，并支持窗口重新获得焦点时自动检测文件变更静默刷新
- **Windows 资源管理器缩略图扩展与双层格式图标（#18）**：提供可选独立缩略图 DLL（支持 `JXL` / `SVG` / `SVGZ` / `TIFF` / `ICO` / `TGA` / `PNM` / `QOI` / `RAW` 及可选常见格式，含「推荐 / 全选 / 关闭」快捷预设）；新增 8 组双层格式文档图标（大图显示完整扩展名，16–32px 小图显示高对比单字母徽标）
- **AI 生成溯源元数据解析**：零依赖支持 **C2PA / JUMBF**（OpenAI `gpt-image`、Google Gemini / Nano Banana、Firefly 等）与 **GB 45438-2025 `AIGC` JSON / `<TC260:AIGC>`**（豆包、Seedream、Qwen 等），并在信息面板中结构化双列展示
- **可选单实例模式（#47）**：`设置 → 浏览与播放` 新增「单实例运行」（默认关闭），开启后再次双击图片直接复用已有窗口

### 体验与交互升级
- **打印预览全面增强（#62、#57）**：自动记住上次打印设置（纸张 / 方向 / 适配 / 页边距 / 色彩 / 双面，份数仍默认 `1` 防误打）；新增 **色彩模式（自动 / 彩色 / 黑白）** 与 **双面打印（单面 / 长边 / 短边）**；改为逐页流式解码与 `PrintFit::Cover` 先裁切再缩放，降低大图打印内存峰值；修复 CUPS `Auto` 方向分组与 `PrintOutcome` 临时文件清理；Windows 下遇到自定义 `PaperKind` 时保持平滑回退默认纸张
- **编辑与裁剪增强（#59、#57）**：裁剪预览区支持滚轮锚点缩放（`100%–800%`）、右键/中键拖动平移与底部 `− / 100% / +` 控件，预览清晰度提升至 `2048px`，弹窗尺寸随窗口自适应；修复**先翻转再裁剪**的顺序问题；改为同目录临时文件原子保存，并支持批量导出跳过损坏文件与部分失败汇总
- **重命名输入框编辑体验（#55）**：重构为标准锚点选区，完整支持 `Shift + ← / → / Home / End` 局部选字、`Ctrl/Cmd + ← / →` 按词跳转与选词、按选区复制/剪切/粘贴/退格与中文 IME 上屏
- **默认应用设置页重做**：采用清爽的 3 列网格单层滚动布局，将 24 种相机 RAW 合并为单个 `RAW` 一键开关并附 **`RAW 明细 ▾` / `收起 RAW ▴`** 展开视图，底部增加克制的系统锁定提示；新增 `设置 → 关于与更新`「去点星 ↗」入口
- **多屏窗口恢复与小窗防挤压**：修复多屏/副屏关闭后启动被重置到主屏默认位置的问题；切换至小屏/低分辨率显示器时自动按可见工作区 `visible_bounds()` 收缩并拉回屏幕内；全局最小窗口尺寸调整为 `560×420`；统一设置、打印、导出、编辑与更新日志弹窗为三段式弹性骨架（固定头尾 + 单层滚动，彻底消除双重滚动）
- **新增 6 枚 Lucide 语义图标**：替换右键菜单与设置页中的错配图标（刷新 `refresh-cw`、重命名 `pencil`、打开方式 `external-link`、工具栏 `panel-top`、全选 `check-square`、软件更新 `download`）；缩略图悬停框统一为高对比亮框，未加载/超限占位格增加淡线框图标
- **快捷键完善（#48、#49）**：新增 `H` 切换工具栏显示（不再因按 `Esc` 退出全屏而误改工具栏设置）、`Cmd/Ctrl+W` 关闭窗口、`Cmd/Ctrl+Q` 退出应用、`Ctrl/Cmd+Shift+C` 复制图片文件路径，以及 macOS `Cmd+Backspace`（移入废纸篓）/ `Ctrl+Cmd+F`（全屏）；删除确认弹窗支持 `Enter` 直接确认（#40）；OCR 模式下双击空白处即可退出

### 安全与稳定性加固
- **自动更新加固（#56）**：所有 `curl` 强制 `--proto =https --proto-redir =https`，严格校验受信任 HTTPS 主机白名单、禁用 `userinfo (@)` 与路径穿越；升级包与 `.sha256` 优先直连 GitHub Releases，不可达时自动回退至自有 Cloudflare 边缘缓存镜像（照顾国内网络）；流式 64 KiB 计算 SHA-256、独立临时下载目录、启动安装器前 `symlink_metadata` 校验；Windows 静默升级保留用户原有自定义安装目录（#35）
- **元数据与设置文件安全（#56）**：JSON 解析限制递归深度上限与尾部垃圾校验，PNG `zTXt` / `iTXt` 解压限制单块及累计预算（64 块 / 8 MiB）防压缩炸弹，XMP/EXIF 有界首尾读取；`settings.ini` 改为原子写入，读取失败时不覆盖原配置
- **缩略图缓存封顶（#57）**：内存缩略图缓存限制 `1024` 条（LRU 淘汰），并标记失败路径避免损坏文件反复重试

### 修复
- **修复 Ubuntu 26.04 Wayland Dock 图标显示为默认齿轮（#60）**：窗口创建补充 `app_id: Some("viewrs")`，`viewrs.desktop` 补充 `StartupWMClass=viewrs`
- **修复小窗口下鼠标移入缩略图时主图闪动**：`is_compact_window()` 改判真实窗口尺寸 `window_size`，彻底消除 `340–496px` 矮窗下的布局震荡
- **修复小图在「适应窗口」模式下不自动放大的问题（#44）**
- **移除顶栏重复显示的图片分辨率与缩放比例文本（#39）**
- **对齐设置弹窗四个圆角并在打开模态弹窗时隐藏右上角信息浮层**

## [v0.2.37] - 2026-12-28

### 新增功能
- **图片排序方式配置（#24）**：新增 `设置 → 浏览与播放 → 浏览与缩放 → 排序方式`，采用清爽的单列下拉菜单与独立 `↑ / ↓` 升降序切换，支持 **名称（自然序，默认）/ 修改日期 / 创建日期 / 大小 / 扩展名**，切换后无需重新扫盘即可对当前目录原地重排并保持当前图片不变；默认名称与扩展名排序保持零额外磁盘 `stat`，时间/大小排序仅单次读取元数据并以自然序稳定兜底

### 体验与可靠性提升
- **更新检查与下载双源回退**：新增 Cloudflare 边缘缓存镜像源（`https://dl.942159879.xyz`）优先检测与下载（5 分钟边缘缓存 + WAF 限流），不可达或校验失败时自动回退至 GitHub Releases，并严格保持受信任 HTTPS 域名白名单与 SHA-256 强制校验
- **爱发电赞助入口**：仓库与各语言 README 新增 `.github/FUNDING.yml` 与低调的爱发电赞助链接

### 修复
- **修复窄窗口下顶栏与底栏元素重叠（#30）**：为顶/底栏增加溢出裁剪与渐进隐藏策略，窗口收窄时保持控件清晰不互压
- **支持拖拽左上角应用图标移动窗口（#33）**：将左上角图标提取至外层顶栏并保留至最小窗口宽度，支持直接按住图标拖动窗口
- **修复 macOS Clippy 警告**：移除 `open_with_system_chooser` 中多余的 `return` 语句

## [v0.2.36] - 2026-12-27

### 新增功能
- **原生 4 语言实时切换（i18n）**：内置 **简体中文 / 繁體中文 / English / 日本語** 及 **跟随系统** 自动识别（`设置 → 外观与显示 → 语言`），无需重启即时生效；「关于」页简介固定保持中文主位、英文辅位
- **精简画布右键菜单**：顶部集成 4 个高频图标快捷按钮（复制图片、左转 90°、右转 90°、适应 / 1:1 切换），下方提供无边框贴图、全屏、图片信息、编辑、**打开方式…**、转换格式、打印、在资源管理器/访达中显示、重命名、移入回收站与设置入口
- **原生系统「打开方式」**：右键点击 **打开方式…** 或按快捷键 `Alt+E`（macOS 为 `⌥E`），直接唤起系统原生程序列表打开当前图片，无需在设置中手动配置路径（#22）
- **记住窗口位置与尺寸 & 启动窗口模式**：新增 `设置 → 外观与显示 → 启动窗口`，支持 **记住上次 / 默认 / 最大化 / 全屏**；多屏拔屏后自动校验并回退居中显示（#22）
- **自由拖动图片开关**：新增 `设置 → 浏览与播放 → 自由拖动图片`；关闭后未放大超出窗口的图片会锁定居中、防止误拖（#22、#23）
- **鼠标中键行为配置**：新增 `设置 → 浏览与播放 → 鼠标中键`，可选 **无（默认） / 1:1 切换 / 关闭窗口**（#22）
- **「快捷键」设置页签**：集中展示全部快捷键与鼠标手势（含打开方式、右键菜单、中键操作），自动适配 macOS（`⌘ ⌥ ⇧ ⌫`）与 Windows/Linux 键帽符号

### 体验与性能提升
- **视图模式快捷键调整**：`1` 适应窗口 / `2` 实际尺寸 1:1 / `3` 无边框贴图（兼容 `Ctrl/Cmd` 组合键）
- **仿 macOS 弹性缩略图栏**：支持自定义显示数量（`5 / 7 / 9 / 11 / 15` 张），采用无边框悬浮轨道与临界阻尼弹簧滑动动画
- **大图快速切换更跟手**：未命中高清缓存时 0ms 使用缩略图同帧占位，连按快翻自动防抖避免排队卡顿
- **动效与交互克制优化**：悬浮栏/翻页按钮/信息浮层加入柔和非对称淡入淡出，双击与按钮缩放支持光标锚定过渡，并遵循系统减少动态效果设置

### 修复
- **修复重命名等弹窗内按左右方向键或快捷键误触发画布切图的问题**（Fixes #21）
- **修复全屏或最大化状态下进入无边框贴图时窗口位置异常及无法恢复的问题**：自动还原并加工作区越界居中兜底
- **统一全屏与窗口下的工具栏/翻页按钮隐藏逻辑**：严格遵循用户在设置中的「常驻 / 自动隐藏 / 隐藏」选项

## [v0.2.35] - 2026-12-27

### 修复与体验优化
- **修复 Windows 默认关联后 Everything / 资源管理器不显示图片缩略图**：为 `ViewRS.Image.<ext>` 挂接 Windows 系统内置图片缩略图提供程序（`IThumbnailProvider`）并补齐 `PerceivedType=image`（老用户升级后在「设置 → 默认应用」点击一次「应用」即可恢复缩略图）
- **修复操作栏自动隐藏后卡死无法恢复的问题**：`2秒 / 3秒 / 5秒` 自动隐藏期间不再拦截鼠标移动，任意晃动鼠标即可立即唤醒工具栏
- **优化「工具栏显示 → 不显示」恢复体验**：鼠标移至窗口顶部边缘可自动临时呼出顶栏（方便点设置、最小化或关闭），按 `Esc` 可一键恢复常驻工具栏

## [v0.2.34] - 2026-12-27

### 性能提升
- **数万文件超大目录秒开（错峰异步加载）**：打开单张图片时直接解码首图，不再等待整个目录扫描完成；同目录文件枚举与自然序排序移至后台异步执行并无缝补全列表与预读
- **目录扫描与排序大幅提速**：优先按文件名过滤扩展名，直接复用系统目录项属性消除数万次额外磁盘查询与路径规范化，自然序排序改为零堆分配切片比对，数万文件目录扫描耗时从秒级降至百毫秒级

### 修复
- 修复 macOS CI Clippy 下的 `unused_mut` 编译警告

## [v0.2.33] - 2026-12-27

### 新增与交互体验
- 新增「窗口置顶」（`Ctrl+T`）与「无边框贴图模式」（快捷键 `2` 或三态点击 `1:1` 按钮）：根据当前窗口大小自动贴合图片比例、隐藏顶/底栏并支持直接拖拽画面移动窗口，切图与旋转自动重新贴合，按 `Esc` 一键退出并恢复原窗口
- 新增触控板双指捏合缩放与顺滑像素级滚轮翻图（Windows 11 精密触控板与 macOS 触控板原生支持）
- 新增可自定义的「工具栏位置（顶部 / 底部）」、「工具栏显示（不显示 / 2秒 / 3秒 / 5秒 / 常驻）」、「左右切换按钮（不显示 / 2秒 / 3秒 / 5秒 / 常驻）」以及「鼠标滚轮行为（缩放 · Ctrl 切图 / 切图 · Ctrl 缩放）」
- 新增 `F2` 快捷键就地重命名当前图片
- 顶部栏收紧为更紧凑的 40px；底部工具栏直接整合进单底栏并保留进度条，不多占画面高度
- 应用内更新卡片直接内嵌至「设置 → 关于与更新」，不再单独弹窗；补充中英双语简介与 GitHub Issues 问题反馈直达入口

### 修复与格式兼容
- 修复 macOS 在 Finder 双击图片或通过 `open` 命令启动时停留在空状态页的问题（同时支持冷启动与运行中再次双击切图）
- 修复含 `<text>` 文字节点的 SVG / SVGZ 矢量图无法渲染中英文字体的问题
- 放宽超高分辨率大图的解码像素与内存上限（支持最高 65536×65536 / 2 GiB），修复上亿像素超大图打开失败的问题
- 修复内嵌非 RGBA PNG 的 `.ico` 图标、无文件头魔数的 `.tga` 图片以及改后缀伪装 `.jxl` 的文件解码失败的问题；单张解码失败时展示清晰错误提示而非空状态页
- 修复 Windows 属性页中软件描述多余的 `Minimalist` 字样

### 开源协议
- 项目正式切换为标准 OSI **MIT License**

## [v0.2.32] - 2026-12-26

### 修复
- 超清大图放大及 macOS Retina 屏浏览时自动切换完整原图，文字与细节清晰不发糊，切走后自动释放内存
- 修复 macOS 顶栏图标与窗口红黄绿按钮重叠的问题

### 新增与优化
- 新增「自动检查更新」设置项，开启后在启动 1 分钟后静默检查，不拖慢开图速度
- 最小缩放比例下限降至 2%，上万像素超大图也能完整适配窗口
- 优化更新说明排版，直接展示面向用户的精炼中文内容

## [v0.2.31] - 2026-12-26

### 性能提升
- 大图与缩略图全面启用 SIMD 硬件加速缩放，高清照片打开明显提速
- 切图改为后台异步解码与零延迟双线程预读，连续快速翻图不再卡顿
- 减少磁盘重复读取与多余像素转换，日常浏览更省资源

### 优化
- 应用内更新新增实时下载进度条，升级重启后展示简洁更新说明
- 精简设置中心与各弹窗里的冗余提示文案，界面更干净

## [v0.2.30] - 2026-12-25

### Improved
- **VSync-locked dual-layer image transitions (`src/app.rs`)**:
  - Replaced the fixed `16ms` timer loop with `window.request_animation_frame()` so transitions run at native monitor refresh rate (60/120/144Hz) starting from the exact first painted frame.
  - Added outgoing-image snapshot rendering (`TransitionPrev`) with automatic GPU texture cleanup on completion, delivering smooth slide-out + slide-in (`260ms`, quartic ease-out, adaptive `180–420px` distance), cross-fade (`220ms`), and zoom (`240ms`) transitions.
- **Default Apps UX (`src/app.rs`)**:
  - Clicking **「应用」** now automatically opens Windows Settings → Default Apps → ViewRS when any selected format requires OS confirmation (Windows 11 `UserChoiceLatest` protection).
  - Turned each format row's current handler label into a clickable button (`照片 · 去切换 ›`) that jumps directly to system Default Apps without toggling the row switch.

## [v0.2.29] - 2026-12-25

### Added
- **Redesigned 2-pane Settings dialog with local persistence (`src/settings.rs`, `src/app.rs`)**:
  - Sidebar navigation (`外观与显示`, `浏览与播放`, `默认应用`, `关于与更新`) with iOS/macOS-style Cell Groups and automatic persistence to `%APPDATA%\ViewRS\settings.ini` (macOS/Linux config dirs).
  - Configurable **幻灯片切换间隔** (`1–10s`), **首尾循环翻图**, **滚轮缩放步进** (`10%–25%`), **切图过渡动画** (`淡入` / `滑动` / `缩放` / `无`), **动图自动播放**, **左右切换按钮自动隐藏时长** (`2s/3s/5s/常驻`), **全屏工具栏自动隐藏时长**, and **编辑保存覆盖原图** (default off).
- **24-hour disk cache & Cell+Switch UI for Default Apps (`src/associations.rs`, `src/app.rs`)**:
  - Each supported format is rendered as an individual Cell with color-coded icon badge, live current handler, and toggle switch; results are cached on disk (`associations_cache.tsv`) for 24 hours for instant reopening across restarts.
- **Double-click filename to rename & Trash confirmation (`src/app.rs`)**:
  - Double-clicking the top-left filename opens an in-app Rename dialog with full `EntityInputHandler` Chinese IME support while locking the original file extension.
  - `Delete` / Trash button now prompts a confirmation dialog before moving files to the system Recycle Bin.
- **Navigation & Editing ergonomics (`src/app.rs`, `src/editor.rs`, `assets/icons/chevron-*.svg`)**:
  - Added auto-hiding floating `<` / `>` stage navigation buttons (reappear on mouse move).
  - Added `Ctrl/Cmd + scroll wheel` for previous/next image switching (plain wheel remains cursor-anchored zoom).
  - Added direct **「保存」** in both Crop/Edit (preserves original format; respects overwrite setting) and Format Converter (always saves into the current folder).

### Fixed
- **Windows Maximize / Restore toggle (`src/app.rs`)**: Removed `top-bar` mouse-down propagation blocking and delegated Windows `Min`/`Max`/`Close`/drag regions natively to `gpui_platform_windows`, restoring proper maximize ↔ restore and Windows 11 Snap Layouts.
- **Modal background lock (`src/app.rs`)**: Blocked background canvas wheel zoom and double-click bleed-through while any modal dialog is open.
- **Filmstrip active-item tracking & faster thumbnails (`src/app.rs`, `src/decoder.rs`)**: Switched filmstrip to an adaptive centered sliding window with wheel flipping, removed `缓冲` status text, and decoded `160px` thumbnails in a single pass via `decode_file_with_limit`.
- **Format display & Info panel close (`src/decoder.rs`, `src/app.rs`)**: Displayed `.jpg` files as `JPG` (and `.tif` as `TIF`) when matching actual content; added `×` close button and click-outside dismissal to the `I` image info overlay.

## [v0.2.28] - 2026-12-25

### Changed
- **Unified Settings dialog with Cell Group layout (`src/app.rs`)**:
  - Consolidated appearance/display toggles (**主题**, **透明底纹**, **底部缩略图栏**), **默认应用** (per-format file associations), and **关于与更新** into one clean Cell Group Settings dialog (`Ctrl/Cmd+,` or top-bar gear icon).
  - Decluttered the top bar (removed redundant `主题` and `透明底纹` buttons while preserving `L` and `T` shortcuts), removed the out-of-place update footer from the `I` image info overlay, and simplified the empty-state footer to a single `设置` entry.
- **Format Converter icon (`assets/icons/convert.svg`, `src/assets.rs`, `src/app.rs`)**:
  - Replaced the misleading `download.svg` icon on the **转换格式** button with a bidirectional convert (`⇄`) icon (`convert.svg`).

## [v0.2.27] - 2026-12-25

### Added
- **Per-format default app / file association settings (`src/associations.rs`, `src/app.rs`, `assets/icons/settings.svg`)**:
  - Accessible via the top-bar settings icon, `Ctrl/Cmd+,`, or the empty-state footer (`默认应用`).
  - Lists **only** the image formats supported by the current build (`scanner::supported_extensions()`), displaying each extension's current system default app (supports Windows 11 `UserChoiceLatest` & `UserChoice`, Linux `xdg-mime`, and macOS guidance).
  - Supports per-extension toggles, `常用` / `全选` / `清空` / `刷新` quick actions, per-user `HKCU` `RegisteredApplications` / `Capabilities\FileAssociations` registration (zero admin required, immediate default for unlocked types like `.jxl`/`.qoi`/`.tga`/`.pnm`), and a one-click **`系统默认应用…`** button jumping straight to Windows Settings → Default Apps → ViewRS.

## [v0.2.26] - 2026-12-21

### Fixed
- **Prevent duplicate per-user / per-machine Windows installs (`packaging/windows/ViewRS.iss`, `src/updater.rs`)**:
  - Removed `PrivilegesRequiredOverridesAllowed=dialog` from Inno Setup so `.exe` installs strictly per-user (`%LocalAppData%\Programs\ViewRS`), matching `ViewRS.wxs` (`InstallScope="perUser"`).
  - Passed `/CURRENTUSER` in `launch_windows_silent_installer` so built-in upgrades always update the single per-user installation without UAC prompts.

## [v0.2.25] - 2026-12-21

### Fixed
- **Windowed-mode top bar and bottom bar auto-hiding (`src/app.rs`)**:
  - Previously, `CHROME_IDLE_TIMEOUT` hid the custom titlebar (including window controls), toolbar, and bottom status bar after `2.6s` even in normal windowed mode, causing the entire chrome to vanish on the next repaint and reappear on mouse move.
  - Windowed mode now keeps the top bar and bottom bar permanently visible with stable stage insets; idle auto-hide is restricted strictly to fullscreen mode.

## [v0.2.24] - 2026-12-21

### Changed
- **Display proxy downsampling (`src/decoder.rs`, `src/cache.rs`, `src/app.rs`)**:
  - Large images (> `2048px` max edge) now decode to a crisp `2048px` display proxy (`DISPLAY_PROXY_MAX_EDGE = 2048`) for viewport viewing (`3844×2164` drops from `31.7 MB` to `9.0 MB` per image — **3.5× less RAM** and smaller D3D11 textures).
  - Original dimensions remain displayed accurately in the titlebar, status bar, and `I` info panel; **Copy**, **Print**, **Edit**, and **Format Convert** seamlessly load the full-resolution original with zero quality loss.
  - Tightened `ImageCache` budget to **`3 entries / 48 MiB`** (smooth `±1` neighbor flipping with dramatically lower memory footprint on large photo folders).

## [v0.2.23] - 2026-12-21

### Fixed
- **GPUI GPU texture atlas leak (`src/cache.rs`, `src/app.rs`)**:
  - Previously, `cx.drop_image(...)` was never called, leaving every viewed 4K image, rotation, animation frame, and editor preview permanently pinned in GPUI's D3D11 sprite atlas (`276+ MB` PrivateWS / `419+ MB` PrivateBytes after browsing a large photo folder).
  - Added an eviction queue to `ImageCache` and called `cx.drop_image(...)` immediately whenever switching images, rotating, replacing `editor_preview`, closing preview dialogs, or evicting cached entries.
  - Tightened `ImageCache` defaults to `4 entries / 96 MiB` (retains current + `±1` neighbor while strictly bounding RAM).

## [v0.2.22] - 2026-12-21

### Changed
- **Zero startup network activity (`src/app.rs`, `src/updater.rs`)**:
  - Removed automatic startup update check completely — updates are now checked **manually only** via the empty-state screen or `I` info panel, eliminating startup `curl.exe` subprocesses and network spikes.
  - Manual update checks now probe the un-rate-limited `github.com/.../releases/latest` redirect first (avoiding `403` stalls), and only call the REST API for release notes when a newer tag exists.
- **Lazy metadata loading & delayed preload (`src/metadata.rs`, `src/app.rs`)**:
  - Split `ImageMetadata::basic_from_path` (cheap `stat` only, zero extra file reads) from `load_details` (EXIF / GPS / AI / XMP), which runs **only** when the user opens the `I` info overlay.
  - Delayed background neighbor preloading by `500 ms` with generation cancellation so opening a large photo folder or rapidly flipping images stays snappy with lower CPU spikes.

## [v0.2.21] - 2026-12-21

### Changed
- **Format Converter dialog polish (`src/app.rs`)**:
  - Renamed `导出` labels consistently to **`转换格式`** (`转换格式 · …`, `批量转换 (X / Y)`, `范围`, `格式`, `尺寸`, `保存到`, `转换`).
  - Added a **`复制`** button to the Format Converter dialog footer (applies active resize / editor changes and copies the image directly to clipboard).
  - Default target format now picks a different format automatically (`PNG` → `JPEG`, others → `PNG`).

## [v0.2.20] - 2026-12-21

### Changed
- **Minimal dialog copy**: Removed explanatory titles, hints, and footer prose across the Editor (`编辑`), Export (`导出`), and Print dialogs for a cleaner, Apple/native-style interface.
- **Editor default Copy action**: Added **`复制`** as the default primary button in the Editor dialog footer (copies the edited/cropped image directly to the clipboard), alongside `另存为` and `导出…`.

## [v0.2.19] - 2026-12-21

### Fixed
- **Update checker HTTP 403 rate-limit fallback (`src/updater.rs`)**: Automatically falls back to the un-rate-limited `github.com/.../releases/latest` web redirect when `api.github.com` returns `403` (common on shared proxy IPs), deriving the latest tag and verified `.sha256` download URLs reliably.

## [v0.2.18] - 2026-12-21

### Added
- **Lightweight image editor & visual drag crop (`Ctrl/Cmd+E`, `src/editor.rs`)**:
  - Interactive dual-pane editor with real-time downscaled preview (`900px` max edge for zero lag on 4K images).
  - Visual drag-to-crop stage with dimmed mask outside the crop box, **move & redraw** support, aspect ratio locks (`自由` / `1:1` / `4:3` / `16:9` / `3:4` / `9:16`), and live output pixel size display.
  - Horizontal/vertical flips, 90° CW/CCW rotation, brightness / contrast / saturation steppers (`-100..=100`), grayscale (alpha-preserving), invert, and one-click reset.
  - Non-destructive save: quick save as `_edited.png` copy or hand off directly to the Export / Format Converter dialog.
- **Batch format converter & resizer (`Ctrl/Cmd+S`, `src/editor.rs`)**:
  - Supports **Current / All / Custom** selection with scrollable file picker and `‹ 1 / N ›` live preview.
  - Converts to `PNG`, `JPEG` (quality presets `75`/`85`/`90`/`95`/`100`, alpha composited over white), lossless `WebP`, `BMP`, `TIFF`, `ICO` (auto-capped to `256px`), `QOI`, and `TGA` with zero new dependencies.
  - Aspect-preserving resize presets (`原尺寸` / `75%` / `50%` / `25%` / `≤3840` / `≤1920` / `≤1080`, never upscaling `MaxEdge`) and original/custom output folder with automatic anti-overwrite renaming.
- **New embedded Lucide icons**: Added `assets/icons/crop.svg` and `assets/icons/download.svg` (`23` embedded SVG icons total).

## [v0.2.17] - 2026-12-21

### Changed
- **Major memory optimization (single-buffer architecture)**:
  - Dropped duplicate `rgba: Arc<RgbaImage>` from `DecodedImage` and `AnimationFrame` (`src/decoder.rs`), keeping only a single premultiplied BGRA8 `RenderImage` buffer (**8B/px → 4B/px**, cutting pixel memory in half). Rotation operates directly on BGRA bytes losslessly; RGBA conversion happens on demand only for clipboard copy and printing.
  - Replaced `rgba.clone()` in `build_render_image` with in-place ownership conversion (`build_render_image_owned`), eliminating transient full-image allocation peaks during decoding.
  - Tightened `ImageCache` limits from `12 entries / 512 MiB / PRELOAD_RADIUS = 2` to **`6 entries / 128 MiB / PRELOAD_RADIUS = 1`**, and skipped background preloading for files larger than `20 MiB`.
  - Made the filmstrip **lazy-loaded**: when `show_filmstrip` is collapsed (default), ViewRS no longer decodes folder thumbnails in the background until the user opens the filmstrip (`G` or toggle button).
- **Updated benchmark methodology**: Re-measured against Windows 11 Photos using Task Manager's exact **Active Private Working Set (`PrivateWS`)** metric across both standard JPEG (`32.5 MB` vs `138.9 MB`, **4.3× less**) and a 3-image 4K RGBA PNG folder (`116.0 MB` vs `173.3 MB`, **33% less**).

## [v0.2.16] - 2026-12-21

### Fixed
- **Free image dragging (`src/viewer.rs`, `src/app.rs`)**:
  - Unlocked free panning in `Viewport::pan_by` at any zoom level (including default FitWindow and single-axis fit), keeping a `48px` minimum grab margin inside the viewport so images can never be dragged completely off-screen, while continuing to re-center strictly to `(0, 0)` when zooming back out.
  - Added `.on_mouse_up_out` so releasing the mouse outside the window never leaves drag state stuck, ignored drag starts behind modal dialogs, and added `grab` / `grabbing` cursor feedback.
- **Broadened AI metadata detection (`src/metadata.rs`)**:
  - Added `flate2` zlib decompression (8 MiB cap) for PNG **`zTXt`** and **compressed `iTXt`** chunks.
  - Added **EXIF `UserComment`** (`UNICODE\0` UTF-16BE/LE, `ASCII\0\0\0`, raw UTF-8), **`ImageDescription`**, **`Software`** (displayed in `I` info overlay), and **XMP `<dc:description>`** scanning to support JPEG / WebP / TIFF / PNG `eXIf` AI images.
  - Added recognition for **SwarmUI**, **InvokeAI**, **DreamStudio**, **Midjourney**, and embedded A1111 parameters inside any text chunk alongside Automatic1111 / Forge / NovelAI / ComfyUI.

## [v0.2.15] - 2026-12-21

### Added
- **Built-in update checker & one-click Windows silent upgrade (`src/updater.rs`)**:
  - Zero new Cargo dependencies: checks GitHub Releases API via system `curl`, compares SemVer tags, parses release JSON, and verifies downloaded installers against `.sha256` with a pure-Rust FIPS 180-4 SHA-256 implementation.
  - Performs a silent background check on startup (2s delay) and exposes manual **"检查更新"** buttons in both the empty-state screen and the `I` info overlay footer, plus a top-bar **`更新 vX.Y.Z`** pill when a newer version is available.
  - On Windows, clicking **"立即更新并重启"** downloads and verifies `setup.exe`, invokes Inno Setup with `/VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /NORESTART /AUTOUPDATE`, closes cleanly, upgrades in place, and relaunches the new version automatically (`CloseApplications=yes` + `/AUTOUPDATE` relaunch hook in `packaging/windows/ViewRS.iss`).
  - On macOS and Linux, displays the update notes and opens the corresponding Release download page safely.

### Changed
- **Windows installer**: Registered `.svg`, `.svgz`, and `.jxl` in `SupportedTypes` alongside default format support.

## [v0.2.14] - 2026-12-20

### Fixed
- **Windows printing**: Replaced invalid `Start-Process -LiteralPath` with `-FilePath $env:VIEWRS_PRINT_PATH -Verb Print`, forced UTF-8 console/output encoding to prevent garbled stderr on Chinese Windows, and added automatic fallback to `mspaint.exe /p`.
- **Bottom-right zoom controls**: Stopped mouse-down propagation on `bottom-status-bar`, zoom buttons, `top-bar`, `filmstrip`, `info-overlay`, and `toast-pill` so rapid clicks never trigger double-click fit toggle on the canvas; locked zoom percentage button width to `56px` and refreshed `viewport_size = self.stage_size(window)` before zooming.
- **Toast lifecycle**: Added monotonic `toast_seq` with async auto-dismiss timers (`2.8s` info, `4.5s` error), click-to-dismiss, and single-line truncation (`96` chars max, `560px` max width).
- **`gpui 0.3.0` & Rust 2024 compatibility**:
  - Renamed reserved `gen` identifiers to `generation` in `src/app.rs`.
  - Migrated `.font_semibold()` / `.font_medium()` to `.font_weight(FontWeight::SEMIBOLD / MEDIUM)`.
  - Fixed `render_info_overlay` mismatched return type (`Div` vs `Stateful<Div>`) using `AnyElement`.
  - Added explicit `&ExternalPaths` parameter type on `.on_drop`.
  - Replaced unsupported `"secondary-*"` keybindings in `src/actions.rs` with compile-time `sec!()` macro (`cmd-*` on macOS, `ctrl-*` on Windows/Linux).
  - Fixed temporary value lifetime error (`E0716`) in `src/print.rs` unit tests.
- **Lint & docs hygiene**: Cleared all `cargo clippy --all-targets` warnings, formatted codebase with `cargo fmt`, ignored `/dist` and `*.zip` in `.gitignore`, and aligned icon count (`23`) and printing docs in `README.md` and `THIRD_PARTY_NOTICES.md`.

### Changed
- **Default image formats**: Enabled pure-Rust `svg` (`resvg`) and `jxl` (`jxl-oxide`) Cargo features by default so Release builds support `.svg`, `.svgz`, and `.jxl` out of the box (`avif` remains optional via `--features avif`).
- **Top-left brand logo**: Replaced text `ViewRS` with the embedded transparent-background Rust-gear + mountain-sun icon (`20×20`, hover tooltip `ViewRS`).

### Added
- **Animated GIF / WebP playback**: Multi-frame decoding with browser-standard delay normalization, memory/frame-count caps (`300` frames / `256 MiB`), `Space` play/pause hotkey, bottom-bar frame counter toggle (`1/N`), and rotation-preserving animation playback.
- **AI generation metadata viewer**: Zero-dependency PNG `tEXt` and uncompressed `iTXt` parser supporting Stable Diffusion / Forge (`parameters`), NovelAI (`Comment` / `Description`), and ComfyUI (`prompt` / `workflow`), shown inside the scrollable `I` info overlay with one-click prompt copy.
- **EXIF GPS & one-click map link**: Extracts `GPSLatitude` / `GPSLongitude` / `GPSAltitude` from EXIF, displays formatted decimal coordinates and altitude inside the `I` info overlay, and opens the location in OpenStreetMap safely without shell interpolation.
- **Cross-platform installers & optimizations**:
  - Windows Inno Setup `.exe` (`ChineseSimplified.isl`) and WiX v3.14 `.msi` (zh-CN UI) installers, with GUI subsystem (`windows_subsystem = "windows"`) to suppress empty console windows on release builds.
  - macOS Apple Silicon (`arm64`) and Intel (`x64`) `.dmg` bundles (`ViewRS.app` with generated `.icns` and ad-hoc codesign).
  - Linux `x64` `.deb` package with `.desktop` entry, icon, and runtime `Depends`/`Recommends` declarations compatible with Ubuntu 22.04/24.04 & Debian.
  - Replaced legacy Windows WIA print wizard with a built-in modern Chinese dual-pane **Print Preview & Batch Printing Dialog** featuring real OS printer selection, **Current / All / Custom** range selection, live page navigation (`‹ 1 / N ›`), per-page **Auto** / Portrait / Landscape orientation, `A4`/`A3`/`Letter` paper sizes, `Contain` (default, no cropping)/`Cover` fit modes, `Normal`/`Narrow`/`None` margins, `1–99` copies, and single-job multi-page output via `.NET PrintDocument` (`HasMorePages`) / CUPS `lp`.
- **Repository open-source setup**: Added multi-language READMEs (`README.md`, `README.en.md`, `README.ja.md`), GitHub Actions CI & Release workflows, Dependabot config, `.gitattributes`, bilingual Issue/PR templates, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, and `CHANGELOG.md`.
- **Cleanup**: Removed unused `assets/icons/gallery-horizontal.svg` and `assets/icons/scan.svg` icons (`21` embedded SVG icons total); dropped nightly-only options from `rustfmt.toml`; upgraded GitHub Actions to `checkout@v7`, `upload-artifact@v7`, and `download-artifact@v8`.

## [v0.2.13] - 2026-12-20

### Added
- Full icon-based top bar and bottom status bar with 23 embedded Lucide 24×24 SVG icons (`src/assets.rs`).
- Dedicated `ThumbnailCache` + `ThumbnailLoader` (`160px` max edge) decoding thumbnails outward from the active index.
- Full-width `40px` bottom status bar with thumbnail toggle, image metadata, progress bar, and zoom controls.
- Distinct `actual-size.svg` icon separating Fit/1:1 toggle from fullscreen maximize/minimize.
- `SimpleTooltip` bilingual/Chinese shortcut tooltips across all 20+ icon buttons.
- Final transparent-background Scheme B app icon (`assets/icon.png` 512×512 RGBA and 7-frame `assets/icon.ico`: 16/24/32/48/64/128/256) embedded via `build.rs` + `winresource`.

### Changed
- `fit_zoom` fills available stage edge-to-edge without the previous `0.94` padding margin.
- Fullscreen enforces pure `#000000` canvas with zero top/bottom insets in both themes.
- Filmstrip defaults to collapsed (`show_filmstrip = false`) on startup.
- Empty state top bar hides redundant filename/percentage placeholders and distinguishes primary (`打开图片…`) vs secondary (`打开文件夹…`) buttons.

### Fixed
- Fixed blank Windows window control icons by applying explicit `.text_color(...)` and `.flex_shrink_0()` on `svg()`.
- Fixed misplaced unit tests inside `enum FitMode` in `src/viewer.rs`.
