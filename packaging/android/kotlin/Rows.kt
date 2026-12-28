package app.calma.todo

import android.content.Context
import android.content.Intent
import android.graphics.Paint
import android.view.View
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import org.json.JSONObject

/** The rows of the list widget, which the launcher asks for one at a time. */
class Rows : RemoteViewsService() {
    override fun onGetViewFactory(intent: Intent) = object : RemoteViewsFactory {
        private var look = JSONObject()
        private var rows = emptyList<JSONObject>()

        override fun onDataSetChanged() {
            val list = JSONObject(String(Core.ask(this@Rows, "list")))
            look = list.getJSONObject("look")
            rows = list.getJSONArray("rows").let { all -> List(all.length(), all::getJSONObject) }
        }

        override fun getCount() = rows.size
        override fun getItemId(position: Int) = rows[position].getLong("id")

        override fun getViewAt(position: Int): RemoteViews? {
            // The list may shrink between one question of the launcher and the next.
            val row = rows.getOrNull(position) ?: return null
            val title = row.getString("title")
            val done = row.getBoolean("done")
            val state = if (done) R.string.done else R.string.to_do
            return RemoteViews(packageName, R.layout.row).apply {
                setTextViewText(R.id.title, title)
                setTextViewText(R.id.time, row.getString("when"))
                val late = row.getBoolean("late")
                val ink = if (late) "late" else if (done) "muted" else "text"
                setTextColor(R.id.title, look.color(ink))
                setTextColor(R.id.time, look.color(if (late) "late" else "muted"))
                val light = look.getBoolean("light")
                val pane = if (light) R.drawable.row_light else R.drawable.row_dark
                setInt(R.id.pane, "setBackgroundResource", pane)
                val strike = if (done) Paint.STRIKE_THRU_TEXT_FLAG else 0
                setInt(R.id.title, "setPaintFlags", strike or Paint.ANTI_ALIAS_FLAG)
                setImageViewResource(R.id.tick, if (done) R.drawable.done else R.drawable.to_do)
                setInt(R.id.tick, "setColorFilter", row.color("color"))
                setContentDescription(R.id.tick, getString(state, title))
                // The circle hides the line behind it, in the colour of the glass.
                setInt(R.id.hole, "setColorFilter", look.color("node"))
                setInt(R.id.check, "setColorFilter", look.color("node"))
                setViewVisibility(R.id.check, if (done) View.VISIBLE else View.GONE)
                setInt(R.id.line, "setBackgroundColor", row.color("color"))
                val next = rows.getOrNull(position + 1) ?: row
                setInt(R.id.next, "setBackgroundColor", next.color("color"))
                val tick = Intent().putExtra(Tasks.TASK, row.getLong("id"))
                setOnClickFillInIntent(R.id.tick, tick)
            }
        }

        override fun hasStableIds() = true
        override fun getViewTypeCount() = 1
        override fun getLoadingView(): RemoteViews? = null
        override fun onCreate() {}
        override fun onDestroy() {}
    }
}
