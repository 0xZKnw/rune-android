package tech.rune.android

/** JNI hook that hands Android's private paths, device label and time-zone offset to Rune. */
object RuneHost {
    @JvmStatic external fun nativeConfigure(
        filesDir: String,
        cacheDir: String,
        device: String,
        tzOffsetMinutes: Int,
    )
}
