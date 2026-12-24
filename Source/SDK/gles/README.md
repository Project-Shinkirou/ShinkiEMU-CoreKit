# CoreKit 原生渲染与媒体接线

SDK 为已有 GLES 3 渲染器提供离屏环境。原引擎决定渲染顺序、界面、输入语义、音画时钟、存档和游戏数据版本。宿主仍然使用 ABI v4。所有组件均可单独选用。

## 构建

在核心的 CMake 中加入以下两行。通过 COREKIT 指定与 Manager 使用的 ABI 布局匹配的 CoreKit 检出。

```cmake
add_subdirectory("${COREKIT}/Source/SDK/gles" corekit-gles)
target_link_libraries(my_core PRIVATE shinki_gles)
```

需要 C++17、EGL 和 GLES 3 头文件。Linux 使用系统 EGL/GLESv2，Android NDK 链接 EGL/GLESv3。Windows 指定 SHINKI_GL_INCLUDE、SHINKI_EGL、SHINKI_GLES，分别指向 Khronos 头文件根目录和 ANGLE 两个导入库。运行时动态库放在核心库旁边。发布前核实驱动、依赖和许可证。测试使用的 Android Emulator DLL 不随 SDK 分发。

只用 C 接口时，把 Source/SDK/include 和 Source/FamilyApi/shinki-emu-abi/include 加入包含目录即可。shinki_services.h 的 shinki_find_service 匹配服务名和精确版本，区分缺失、版本不兼容和表无效。服务数组仅在 open 时有效。shinki_audio_output_v1 复制带校验的宿主音频表。使用它的核心还需在扩展查询中提供 audio_output 标记，按 48 kHz 双声道 f32 提交已混音的 PCM，处理背压、取消和关闭。

## GLES 生命周期

```cpp
#include <shinki_gles.hpp>
using namespace shinki::gles;

// 在宿主 GL 线程调用。parent 不拥有 EGL 资源。
auto parent = Context::borrow_current();
Context worker(parent.display(), 1920, 1080, &parent);
{
    auto current = worker.bind();
    Program pass(originalVertex, originalFragment);
    VideoTexture image;
    if (image.upload(decodedBgraView, seekGeneration)) {
        glUseProgram(pass.id());
        glBindTexture(GL_TEXTURE_2D, image.id());
        // 上游负责设置 uniform、提交顶点和绘制。
    }
}
```

- 纯离屏环境可直接用 Context(display, width, height)，调用方先初始化 EGLDisplay，并在所有上下文销毁后终止它。绑定对象退出作用域时恢复线程原先的 API、上下文和读写表面。调用方负责避免同一上下文同时在多线程绑定。
- 窗口或 GLSurfaceView 拥有的上下文只借用一次，不能通过 SDK 重新绑定。上下文丢失后废弃旧组的纹理和待处理工作，在下一次 onSurfaceCreated 重建。GPU 对象在所属组仍绑定时析构。异常由核心入口转换成 ABI 状态码。
- Context::Handoff 在生产者绑定期间插入 GPU 栅栏并 flush。用线程安全队列交给同组消费者，调用 acquire 后重新绑定返回的纹理。令牌只消费一次。生产者保留纹理所有权，在收到反向交接或确认消费者完成之前不得改写或释放。放弃的令牌仍需在同组上下文内析构。
- Capture<N>::read 从当前可读帧缓冲区输出顶行优先、忽略 alpha 的 RGBA8 完整帧，复用 CpuFramePool。传入纳秒时间戳和宿主帧身份。宿主须释放每份租约；所有槽位被占用时返回 CAPACITY。跨上下文共享仅限 EGL 共享组。交给当前 Manager 的 CPU 帧路径仍有 glReadPixels 和翻行成本。没有跨进程或 GLES 到 WGPU 的零拷贝承诺。

## 视频

启用 shinki-emu-sdk 的 video 特性。在 VideoDecoderWorker::open_preferred_file 的闭包中调用 stage_movie_range，传入已核对的字节范围、缓存目录、VideoLimits 和取消标志。默认编码大小上限仍为 256 MiB。范围暂存使用最多 1 MiB 的中转缓冲。平台解码器可能另行读取完整压缩片段，跳转还可能重新打开流。

Rust 端从 Seeked 响应取得当前 generation，使用 BgraView::from_packet 校验帧代次和字节长度。在同步 FFI 调用中传递指向 BgraView 的指针，C++ 对应 shinki_video.h 的 const ShinkiBgraView*。在回调返回前完成上传。禁止在回调外保留指针。VideoTexture 支持紧密 BGRA 和带行距的 RGBA，纹理存储在分辨率不变时复用。BGRA 用 GLES 纹理通道映射采样。原始字节顺序仍是 BGRA，直接把该纹理作为 FBO 附件读取时不应用采样通道映射。

## Android

原生模块通过 shinki_emu.h 的 AndroidContextV1 扩展返回 shinki::android::Application::extension()。表头遵守 ABI v4，查询版本为 1。只借用 JavaVM 与 Application 全局引用。Application::Thread 管理线程附着，通过应用 ClassLoader 解析已打进应用的 Java 类。调用者负责处理 JNI 异常并释放局部引用。

应用工程把 android/RendererHost.java 纳入源码集。Activity 在主线程提供 ViewGroup、接收 GLSurfaceView 并创建原渲染器的工厂、上游释放回调，随后转发 pause、resume 和 close。参考 tests/RendererContract.java。宿主仍需拥有 Activity、Java 类和资源。原生核心 ZIP 单独加载时不会自动安装 Java 类、启动 Activity 或创建覆盖层。

## Mahoyo 契约验证

验证只读取外部检出和合法安装。不要把生成的着色器、样本、测试动态库或截图纳入发布包。以下命令从 CoreKit 根目录运行。

```sh
cargo test --locked -p shinki-emu-sdk --features video --lib --test video_worker --test video_pcm
cargo build --locked -p shinki-emu-sdk --features video --example video_range
cmake -S Source/SDK/gles -B .work/gles/native -G Ninja -DSHINKI_GLES_TESTS=ON -DSHINKI_MAHOYO_SOURCE=/path/to/mahoyo
cmake --build .work/gles/native
.work/gles/native/tests/services
python Source/SDK/gles/tests/prepare.py "/path/to/Steam/game" .work/gles/sample target/debug/examples/video_range
shinki-emu-headless run --core .work/gles/native/tests/libshinki_emu_gles_fixture.so --game-dir .work/gles/sample --audio-device nullaudiodevice --frames 12 --capture-frame 1,4,8,12 --output .work/gles/result
```

Windows 使用 shinki_emu_gles_fixture.dll。准备样本时需要支持 H.264 的 SDK 平台解码器和用于离线提取测试 PCM 的 FFmpeg。可在 Windows 生成样本，再交给 Linux 宿主验证纹理。测试只用时钟驱动的空音频设备。实际检查包括着色器编译、两种像素格式、每个像素的 RGB 误差不超过 1、跨线程共享、非法代次、错误共享组、无效 shader、租约耗尽和跨线程释放。测试程序对两个预绘制画面交替取帧，不执行剧情。实际帧数不代表游戏性能。

Android 编译检查需要 android.jar、JDK 17 和上游声明的 iced-x86 1.21.0。用 javac -proc:none -encoding UTF-8 指定类路径和上游 android/app/src/main/java 源路径，编译 RendererHost.java 和 RendererContract.java。Android NDK 构建另外传入 CMAKE_TOOLCHAIN_FILE、ANDROID_ABI 与 ANDROID_PLATFORM=android-28。没有授权设备时只能记录编译结果。
