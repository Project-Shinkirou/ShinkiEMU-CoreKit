// SPDX-License-Identifier: Apache-2.0
#pragma once
#ifdef __ANDROID__
#include <jni.h>
#include <mutex>
#include <shinki_emu.h>
#include <stdexcept>

namespace shinki::android {
// A borrowed application global reference from AndroidContextV1. Never cache
// JNIEnv. No Activity, renderer, permissions or game state is created by
// negotiation.
class Application {
  inline static std::mutex lock_;
  inline static JavaVM *vm_ = nullptr;
  inline static jobject app_ = nullptr;
  static ShinkiEmuStatus initialize(void *vm, void *app,
                                    ShinkiEmuError *) noexcept {
    if (!vm || !app)
      return ShinkiEmuINVALID_ARGUMENT;
    std::lock_guard<std::mutex> guard(lock_);
    if (vm_ && (vm_ != vm || app_ != app))
      return ShinkiEmuINVALID_STATE;
    vm_ = static_cast<JavaVM *>(vm);
    app_ = static_cast<jobject>(app);
    return ShinkiEmuOK;
  }

public:
  static const ShinkiEmuAndroidContextV1 *extension() {
    static const ShinkiEmuAndroidContextV1 table{
        {sizeof(table), ShinkiEmuABI_VERSION}, initialize};
    return &table;
  }
  class Thread {
    JavaVM *vm_;
    jobject app_;
    JNIEnv *env_ = nullptr;
    bool owner_ = false;

  public:
    Thread() {
      {
        std::lock_guard<std::mutex> guard(lock_);
        vm_ = Application::vm_;
        app_ = Application::app_;
      }
      if (!vm_)
        throw std::logic_error("Android context not negotiated");
      jint rc = vm_->GetEnv(reinterpret_cast<void **>(&env_), JNI_VERSION_1_6);
      if (rc == JNI_EDETACHED) {
        rc = vm_->AttachCurrentThread(&env_, nullptr);
        owner_ = (rc == JNI_OK);
      }
      if (rc != JNI_OK)
        throw std::runtime_error("Cannot attach JNI thread");
    }
    Thread(const Thread &) = delete;
    Thread &operator=(const Thread &) = delete;
    ~Thread() {
      if (owner_)
        vm_->DetachCurrentThread();
    }
    JNIEnv *env() const { return env_; }
    jobject application() const { return app_; }
    // Dotted binary name, app ClassLoader rather than the worker's bootstrap
    // loader. Caller owns the local result and handles any pending Java
    // exception.
    jclass load(const char *name) const {
      if (!name || env_->PushLocalFrame(8) != JNI_OK)
        return nullptr;
      auto cls = env_->GetObjectClass(app_);
      auto get = cls ? env_->GetMethodID(cls, "getClassLoader",
                                         "()Ljava/lang/ClassLoader;")
                     : nullptr;
      auto loader = get ? env_->CallObjectMethod(app_, get) : nullptr;
      if (env_->ExceptionCheck() || !loader) {
        env_->PopLocalFrame(nullptr);
        return nullptr;
      }
      auto type = env_->GetObjectClass(loader);
      auto loadClass =
          type ? env_->GetMethodID(type, "loadClass",
                                   "(Ljava/lang/String;)Ljava/lang/Class;")
               : nullptr;
      auto text = loadClass ? env_->NewStringUTF(name) : nullptr;
      auto result =
          text ? env_->CallObjectMethod(loader, loadClass, text) : nullptr;
      return static_cast<jclass>(
          env_->PopLocalFrame(env_->ExceptionCheck() ? nullptr : result));
    }
  };
};
} // namespace shinki::android
#endif
