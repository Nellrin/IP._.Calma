package app.calma.todo

import android.content.Context
import org.json.JSONObject

/** The tasks, the figures and the drawings, which live in Rust (`src/widget.rs`). */
object Core {
    init {
        System.loadLibrary("calma")
    }

    @JvmStatic
    private external fun call(request: ByteArray): ByteArray

    fun ask(context: Context, what: String, vararg more: Pair<String, Any>): ByteArray {
        val request = JSONObject().put("dir", context.filesDir.path).put("what", what)
        for ((key, value) in more) request.put(key, value)
        return call(request.toString().toByteArray())
    }
}
