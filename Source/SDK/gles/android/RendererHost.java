// SPDX-License-Identifier: Apache-2.0
package org.shinkiemu.corekit;

import android.opengl.GLSurfaceView;
import android.os.Looper;
import android.view.ViewGroup;
import java.util.Objects;
import java.util.function.Consumer;
import java.util.function.Function;

/**
 * Activity-side owner of an existing Android GLES renderer. The Activity supplies
 * the view hierarchy; no Activity reference is stored in the native CoreApi.
 * Attach before the Activity resumes. All methods except requestRender are UI-only.
 */
public final class RendererHost<R extends GLSurfaceView.Renderer> implements AutoCloseable {
    private final ViewGroup parent;
    private final GLSurfaceView view;
    private final R renderer;
    private final Consumer<R> shutdown;
    private volatile boolean closed;
    private boolean paused;

    private static void requireUiThread() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            throw new IllegalStateException("RendererHost requires the main thread");
        }
    }

    public RendererHost(ViewGroup parent, Function<GLSurfaceView, R> create,
                        Consumer<R> shutdown) {
        requireUiThread();
        this.parent = Objects.requireNonNull(parent);
        this.shutdown = Objects.requireNonNull(shutdown);
        view = new GLSurfaceView(parent.getContext());
        view.setEGLContextClientVersion(3);
        view.setPreserveEGLContextOnPause(true);
        renderer = Objects.requireNonNull(create.apply(view));
        view.setRenderer(renderer);
        view.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        try {
            parent.addView(view, 0, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        } catch (RuntimeException failure) {
            shutdown.accept(renderer);
            view.onPause();
            throw failure;
        }
    }

    public R renderer() {
        requireUiThread();
        if (closed) throw new IllegalStateException("Renderer closed");
        return renderer;
    }

    public void requestRender() {
        if (!closed) view.requestRender();
    }

    public void pause() {
        requireUiThread();
        if (!closed && !paused) {
            view.onPause();
            paused = true;
        }
    }

    public void resume() {
        requireUiThread();
        if (!closed && paused) {
            view.onResume();
            paused = false;
            view.requestRender();
        }
    }

    @Override public void close() {
        requireUiThread();
        if (closed) return;
        closed = true;
        try {
            // Give the upstream renderer a chance to enqueue its own GL cleanup.
            shutdown.accept(renderer);
        } finally {
            if (!paused) view.onPause();
            parent.removeView(view);
        }
    }
}
