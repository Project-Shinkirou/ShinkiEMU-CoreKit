# 新核心如何使用共享运行时

第一次接入，先运行 [shared_core 示例](../Source/SDK/shinki-emu-sdk/examples/shared_core.rs)。它在内存中创建一个像素的纹理，检查首帧上传一次、次帧复用，并编译纹理准备与异步文本回调示例。运行它不需要游戏文件、窗口或 GPU 设备。

在 CoreKit 仓库根目录执行

```powershell
cargo +stable run --locked -p shinki-emu-sdk --no-default-features --features runtime,image,gpu-render,resources --example shared_core
```

这个示例只演示运行时复用。独立核心还需要描述符、ABI 入口和生产者自己的构建清单。使用与目标 Manager 匹配的 CoreKit 修订。不同 ABI 版本的动态库不能互换。先核对所用修订是否包含下面的接口。

## 1. 决定代码归属

| 需求 | 首选位置 | 核心保留的内容 |
|---|---|---|
| 会话取消、CPU 帧租约、宿主窗口与异步文本 | CoreKit SDK 的 native 和 runtime | VM 等待点、暂停后允许执行的操作、翻译失败策略 |
| 逻辑分辨率、纹理驻留和可选放大 | CoreKit 的 StageCanvas、SceneTextureResidency、SceneOutput | 绘制顺序、临时资源判定、裁剪与图层语义 |
| 内存缓存、通用图片解码、持久缓存 | ResourceCache、TextureCache、PlaintextCache | 资源键、来源版本、解码器、预算与持久化许可 |
| AFS、PSP 目录、只读程序数据、虚拟按键 | shinki-emu-formats，可通过 SDK 的 afs、psp 启用 | 游戏识别、地址表、按键语义 |
| 工作线程、Kira 通道、桌面 FFmpeg 管道 | shinki-emu-playback | 线程调度、通道号、淡出和解码回退 |
| 设备音频、解码任务、PCM 队列 | SDK 的 device-audio、video | 选择脚本时钟、跳过条件、重复帧规则 |
| 字形、图像、媒体和数学运算 | RoukakuEngine 的 roukaku-text、roukaku-media、roukaku-media-core、roukaku-legacy-media | 原引擎编码、取整模式选择、特效编号 |
| 游戏识别元数据、安装及宿主管理 | shinki-metadata 和 Manager | 生产者声明支持范围并生成自己的包 |

判断边界时，先看移除游戏名、资源编号和脚本指令后是否仍有可测试的输入输出。依赖宿主服务的部分放在 CoreKit。单独读取字节、图片或时间戳就能计算的部分放在 Roukaku。兼容行为由引擎选择，保留旧模式并为新增模式写对照用例。

## 2. 最小依赖

假设新核心与 CoreKit 是同级目录，在生产者根 Cargo.toml 中添加以下依赖。工作区成员可从 workspace.dependencies 继承，路径按声明该依赖的清单所在目录计算。

```toml
[dependencies]
shinki-emu-abi = { path = "../CoreKit/Source/FamilyApi/shinki-emu-abi" }
shinki-emu-sdk = { path = "../CoreKit/Source/SDK/shinki-emu-sdk", default-features = false, features = ["runtime", "resources"] }
```

按需增加 feature。CPU 解释器不用启用 GPU。使用 prepare_sprites 时加 image 和 gpu-render。文字排版加 text，宿主异步替换只需 runtime。读 PSP 数据加 psp，读 AFS 加 afs。image 自动启用 resources。宿主 GPU 或设备音频不可用的平台，按目标拆分 Cargo 依赖并保留软件或宿主路径。

如果核心直接构造 SceneCommand、TextureFrame 或其他 Roukaku 类型，使用与该 CoreKit 工作区相同来源、相同修订的对应 crate。检查 `cargo tree -d` 及 Cargo.lock 中的 source。两个同名同版本包来自不同 Git 修订时，Rust 类型仍可能不兼容。分发时使用生产者已经评审的固定版本与构建配方，避免把本机目录写进发布包。

## 3. 在打开游戏时建立缓存

```rust
use shinki_emu_sdk::ResourceCache;
use std::sync::Arc;

let mut images = ResourceCache::<String, Arc<[u8]>>::new(128, 96 * 1024 * 1024);
let rgba: Arc<[u8]> = Arc::from([255, 0, 0, 255]);
let retained = images.insert("menu/title".into(), rgba.clone(), rgba.len());
assert!(retained);
let in_use = images.get("menu/title").unwrap().clone();
images.clear();
assert_eq!(in_use.len(), 4);
```

这里的数量和字节预算来自 ADV32 的示例。键要区分版本、调色板、缩放、语言等会改变结果的输入。先验证再插入，超预算返回 false，同键的旧记录已移除。get 会更新最近使用顺序。淘汰不撤销外部持有的 Arc。缓存预算只计算已登记的常驻数据，解码中的临时缓冲和外部引用另计。

原生 TextureFrame 优先用 TextureCache。它会校验尺寸、RGBA 长度和单图上限，再交给同一套 LRU。不要用普通缓存代替 GPU 资源释放、持久缓存权限或游戏槽位。

## 4. 每帧提交静态精灵

每个输出创建一份 SceneTextureResidency。构造完 SceneCommand 列表，在提交前调用一次

```rust
output.prepare_sprites(&mut residency, canvas, &mut commands, &[])?;
```

- 整图传空切片。图集传与输入命令等长的 Option<RectI> 数组，非纹理指令对应 None。矩形使用原始纹理坐标。
- 内部先把纹理命令转为上传、精灵与释放，再对本次新增的上传查询放大服务。只在宿主接受后移除对应上传。服务不可用、宿主拒绝、无放大需求或尺寸超限时保留原路径。
- 视频、频繁修改的画布和临时纹理需按核心策略排除。可像 Lucifen 一样先调用 prepare_with_sources，再用 register_scaled_assets 传入 eligible 谓词和注册回调。该低层入口仅处理显式裁剪框。不要在同一帧叠加两个入口。
- 替换输出或提交发生终止性错误时重建驻留状态。不要跨设备沿用旧 ID。逻辑坐标到输出的映射只做一次。

## 5. 在 VM 等待点提交文本

从已验证的宿主请求取得 AsyncTextServiceV1。没有该扩展时保留原有文本路径。AsyncTextClient::new 是 unsafe 边界，调用方必须保证回调线程安全，服务上下文至少存活到所有客户端销毁且工作线程退出。开核时构造一次，之后使用安全方法。

```rust
use shinki_emu_sdk::native::async_text::AsyncTextClient;
// SAFETY: 宿主保证服务表在所有工作线程退出前有效。
let client = unsafe { AsyncTextClient::new(services.clone(), sink) }
    .expect("validated service table");
let items = [(shinki_emu_abi::TEXT_DIALOGUE, "Hello")];
let mut request = client.submit(next_id, &items)?;
```

将 request 与原始 VM 事件保存在同一等待状态。下一次轮询时使用同一客户端或其 clone。

```rust
match client.poll(&mut request) {
    Ok(None) => { /* 保留请求，等待下一次 tick */ }
    Ok(Some(lines)) => { /* 结果已确认，替换原事件并继续 */ }
    Err(cause) => {
        client.cancel(&mut request);
        return Err(cause);
    }
}
```

一次提交 1–128 项，总计不超过 1 MiB。每项最多 MAX_TEXT_BYTES，返回的说话人名字最多 MAX_SYMBOL_BYTES。请求号在未结束请求间保持唯一。SDK 负责检查上下文、一次扩容重试、ID、范围、UTF-8 和 NUL。禁止每帧重新提交。跳过、超时或放弃时使用 cancel，换场景时由负责上下文的对象调用 invalidate。完成的请求不能再次轮询。关闭时先取消等待、唤醒工作线程、归还宿主服务，再释放会话。

Musica 允许玩家重试，保留上层诊断映射。Lucifen 忽略空片段并保留分段索引，等待超过 30 秒回退原文。只有需要消费格式错误的已完成响应时才选 acknowledge_invalid。这个选项不会把错误文本送入游戏。

## 6. 原生会话如何接收命令

已有独立线程的核心，可以只引入 `shinki_emu_sdk::native::pump::CommandPump`。让线程持有接收端。每次等待前后都会检查取消，断开连接时结束循环。以下 8 ms 采用 ADV32、CMVS 和 Musica 的设置，其他核心按自己的等待策略选择。

```rust
use shinki_emu_sdk::native::pump::CommandPump;
use std::time::Duration;

let mut pump = CommandPump::new(receiver, Duration::from_millis(8));
while let Some(tick) = pump.next_tick(|| services.is_cancelled()) {
    // 超时仍返回 tick，此时 command 为 None。
    let reset = engine.advance(tick.command, tick.elapsed_ns)?;
    if reset {
        pump.reset_clock();
    }
}
```

这里的 engine.advance 是核心自定义函数。用暂停、窗口恢复或重试后的 reset 排除不应推进游戏的等待时间。关闭时先设置取消标志，再发送唤醒命令；持锁等待线程退出可能造成死锁。线程创建与回收可直接复用 `shinki_emu_playback::worker::Worker`。Web 使用宿主驱动的协作式 advance，避免阻塞浏览器线程。

## 7. 可选模块与验收

- 解包后的 PSP 游戏可从 psp::usrdir 开始，由调用方检查必要文件。psp::boot::read 只读普通 ELF32 数据。AFS 入口是 afs::index。参考 [格式包](../Source/SDK/shinki-emu-formats/README.md)。
- 需要有界命令队列或直接 Kira 输出时参考 [工作线程和播放包](../Source/SDK/shinki-emu-playback/README.md)。已有宿主音频的核心保留宿主时钟。解码完成、提交 PCM、设备已播放是三个不同的时刻。
- 首先跑示例和公共单测，再用生产者的真实样本验证打开、首帧、文本推进、暂停恢复、切换场景与关闭。对照迁移前的命令流、像素、音频进度与旧帧租约。Web 单独检查协作推进，不能假定可以创建原生线程。
- ABI 或打包发生变化时，通过 Manager 消费端加载实际产物。仅公共代码重构不需要新增 Manager 核心注册。未跑的平台写明原因。所有开发测试在本地执行。

## 8. 轻量桥接与可选工具

只需要交付 CPU 帧的适配层可以仅依赖 `shinki-emu-abi`。先在 CoreKit 根目录运行 `cargo +stable run --locked -p shinki-emu-abi --example cpu_snapshot`。例子展示了发布、上游释放自己的引用、宿主接管、重复查询和最终释放。没有新增 C 服务、符号或结构字段。

| 操作 | API | 需要生产者决定的事项 |
|---|---|---|
| 检查窗口 | WindowState::flags_valid 或 scaled_window_valid | 固定画布可只校验标志，使用缩放值时还要验证有限且为正 |
| 键状态 | InputEvent::key_flags_valid | 坐标、输入代次、焦点、按键映射与文字语义 |
| 组装输出 | FrameSurface::snapshot | 提供准确的 session、output、generation、SurfaceInfo 与时间戳。generation 为 0 时返回 pending |
| 按槽位保活 | CpuLease::share | 每份借用持有一个 Arc。回读槽、超时和丢帧策略由适配器控制 |
| 按借出数限流 | lease_cpu | 共享同一计数器，最多三份，满额时返回 None。不可用它替代 GPU 槽位协议 |
| C++ 帧池 | Source/SDK/include/shinki_cpu_pool.hpp | 在生产者锁内选择和发布槽位，返回租约后允许在其他线程释放。单独编译 cpu_pool_test.cpp 检查生命周期 |

宿主必须只归还一次。CPU 像素的引用不能指向已销毁的会话。禁止把 VM、GPU 或临时回读缓冲作为跨线程释放所依赖的对象。扩展协商时，未知名称返回 UNSUPPORTED，已知名称但版本错误返回 INCOMPATIBLE，两者均清空输出指针。

### 存档与字体

- 启用 `storage` 后用 `storage::replace_file(path, bytes, modified)` 替换已知文件。调用方验证路径并创建目标目录。新槽位使用 `storage::stage_bytes`，验证未占用后选择 persist_noclobber。同步成功不代表多文件事务完成，保留原始缩略图和平台存储提交顺序。
- 启用 `text` 后用 `packaged_font(asset_id, family, face_index, license, target, profile, bytes)` 构造字体记录。接口计算内容摘要和字形覆盖。调用方选择字体、许可证、回退顺序和字格规则。
- 启用 `video` 后用 `video::batch_fits((frames, bytes), limits, required)` 判断下一批预算。未知大小时预留至少一个字节并在收到每个包后再检查硬上限。播放时钟只使用实际可见的设备或媒体位置。

### 与 RoukakuEngine 配合

在同级目录检出匹配版本的 RoukakuEngine。生产者工作区可以在 workspace.dependencies 中声明 `roukaku-legacy-media = { path = "../RoukakuEngine/Engine/Source/Runtime/roukaku-legacy-media" }`。它使用独立的字节、时间和像素参数。构建旧版核心所需的 roukaku-media-core、roukaku-text 等跨包类型仍以对应的 CoreKit 锁定版本为准。无需更改 Manager 的发现规则。

## 按显示帧处理输入与图集采样

通过 `SceneOutput::hosted_target()` 取得宿主目标。支持 `supports_presentation_feedback()` 时，用 `latest_displayed()` 驱动显示状态，用 `resolve_displayed(input.displayed)` 处理历史点击。以会话、目标和 sequence 为键保存命中区域与读档代次。不要将 generation 当作 sequence。查询无结果、过期或读档代次不符时忽略旧输入。反馈不等待 GPU，也不保证物理屏幕已经扫描到该帧。

在 `supports_sprite_sampling()` 为真时，可将普通 Sprite 换成下面的绘制命令。背景可改用 `TextureFilter2D::Linear`。旧宿主继续使用 Sprite，对需要隔离的图块可先单独裁图。

```rust
use roukaku_media_core::{BlendMode, RectI, SceneCommand, TextureFilter2D};
let button = SceneCommand::SampledSprite {
    id: "choice".into(), texture_id: "buttons".into(),
    source: Some(RectI::new(32, 0, 32, 16)),
    destination: RectI::new(8, 8, 96, 48),
    opacity: 1.0, blend: BlendMode::Alpha,
    texture_filter: TextureFilter2D::Nearest, clamp_to_source: true,
};
```

源矩形按原纹理逻辑坐标定义，右边和下边不包含在内。启用边界限制后，采样坐标在片元阶段限制到对应物理像素中心范围，不改变四边形的覆盖区域。详见 [ABI v4](../ABI-v4.md#optional-gpu-scene-services)。
