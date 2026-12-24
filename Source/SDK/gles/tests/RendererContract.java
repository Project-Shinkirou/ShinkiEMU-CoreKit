// SPDX-License-Identifier: Apache-2.0
// Compile-only check in the package owning the non-public upstream renderer.
package org.mahoyo.port;
import android.view.ViewGroup;
import org.shinkiemu.corekit.RendererHost;
import java.util.function.Consumer;
import java.util.function.Function;
import android.opengl.GLSurfaceView;

final class RendererContract {
    static RendererHost<SceneRenderer> bind(ViewGroup parent, SceneRenderer.Assets assets,
            Consumer<Scene> committed, Consumer<String> errors,
            Function<GLSurfaceView, MoviePlayer> movies) {
        return new RendererHost<>(parent,
            surface -> new SceneRenderer(surface, assets, committed, errors, movies.apply(surface)),
            SceneRenderer::shutdown);
    }
}
