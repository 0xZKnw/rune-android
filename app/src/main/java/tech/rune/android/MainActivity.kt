package tech.rune.android

import android.os.Build
import android.os.Bundle
import dev.rune.RuneActivity
import java.util.TimeZone

/**
 * Hosts the Rune Mobile UI (`librune_mobile.so`). The Rune framework's own [RuneActivity]
 * manages the SurfaceView, IME, Back navigation, clipboard and document picker; this subclass
 * only supplies the app's private directories and device label before Rune starts.
 */
class MainActivity : RuneActivity() {
    override fun nativeLibraryName(): String = LIBRARY

    override fun onCreate(savedInstanceState: Bundle?) {
        System.loadLibrary(LIBRARY)
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000
        RuneHost.nativeConfigure(
            filesDir.absolutePath,
            cacheDir.absolutePath,
            "${Build.MANUFACTURER} ${Build.MODEL}",
            offset,
        )
        super.onCreate(savedInstanceState)
    }

    companion object {
        const val LIBRARY = "rune_mobile"
    }
}
