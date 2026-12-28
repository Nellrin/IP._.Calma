package app.calma.todo

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.RemoteViews
import org.json.JSONObject

abstract class Widget : AppWidgetProvider() {
    /** The widget as it should look now, for a space of `w` by `h` dp. */
    abstract fun views(context: Context, id: Int, w: Int, h: Int): RemoteViews

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
        ids.forEach { show(context, manager, it) }

    override fun onAppWidgetOptionsChanged(
        context: Context, manager: AppWidgetManager, id: Int, options: Bundle,
    ) = show(context, manager, id)

    private fun show(context: Context, manager: AppWidgetManager, id: Int) {
        // The launcher gives the narrow and the wide side; which is which depends on rotation.
        val options = manager.getAppWidgetOptions(id)
        val info = manager.getAppWidgetInfo(id) ?: return
        val density = context.resources.displayMetrics.density
        fun side(key: String, least: Int) =
            options.getInt(key).takeIf { it > 0 } ?: (least / density).toInt()
        val w = side(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, info.minWidth)
        val h = side(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, info.minHeight)
        val views = views(context, id, w, h)
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        views.setOnClickPendingIntent(
            R.id.widget,
            PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE),
        )
        manager.updateAppWidget(id, views)
    }

    companion object {
        private val ALL = listOf(
            Ring::class.java, Tasks::class.java, Week::class.java,
            Month::class.java, Count::class.java, Fact::class.java,
        )

        fun updateAll(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            for (kind in ALL) {
                val ids = manager.getAppWidgetIds(ComponentName(context, kind))
                if (ids.isEmpty()) continue
                context.sendBroadcast(
                    Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE, null, context, kind)
                        .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids)
                )
            }
        }
    }
}

/** A widget that is one picture. */
abstract class Picture(private val what: String) : Widget() {
    override fun views(context: Context, id: Int, w: Int, h: Int): RemoteViews {
        val scale = context.resources.displayMetrics.density
        val png = Core.ask(context, what, "w" to w, "h" to h, "scale" to scale)
        val words = String(Core.ask(context, what, "words" to true))
        return RemoteViews(context.packageName, R.layout.picture).apply {
            setImageViewBitmap(R.id.widget, BitmapFactory.decodeByteArray(png, 0, png.size))
            setContentDescription(R.id.widget, words)
        }
    }
}

class Ring : Picture("ring")
class Week : Picture("week")
class Month : Picture("month")
class Count : Picture("count")

/** 2×2: one of the figures of Wrapped. */
class Fact : Widget() {
    override fun views(context: Context, id: Int, w: Int, h: Int): RemoteViews {
        val fact = JSONObject(String(Core.ask(context, "fact")))
        val look = fact.getJSONObject("look")
        return RemoteViews(context.packageName, R.layout.fact).apply {
            setInt(R.id.widget, "setBackgroundResource", card(look))
            setInt(R.id.trophy, "setColorFilter", look.color("accent"))
            for ((view, name, color) in listOf(
                Triple(R.id.label, "label", "accent"),
                Triple(R.id.value, "value", "text"),
                Triple(R.id.detail, "detail", "muted"),
            )) {
                setTextViewText(view, fact.getString(name))
                setTextColor(view, look.color(color))
            }
        }
    }
}

/** 2×N: the tasks by deadline, each with a circle that ticks it. */
class Tasks : Widget() {
    override fun views(context: Context, id: Int, w: Int, h: Int): RemoteViews {
        val list = JSONObject(String(Core.ask(context, "list")))
        val look = list.getJSONObject("look")
        // The address makes the intents of two list widgets different to Android.
        val rows = Intent(context, Rows::class.java).setData(Uri.parse("calma:$id"))
        // The system adds the task to this intent when a row is touched.
        val tick = Intent(TICK, null, context, Tasks::class.java)
        val open = if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
        return RemoteViews(context.packageName, R.layout.tasks).apply {
            setInt(R.id.widget, "setBackgroundResource", card(look))
            setTextColor(R.id.empty, look.color("muted"))
            setRemoteAdapter(R.id.rows, rows)
            setEmptyView(R.id.rows, R.id.empty)
            setPendingIntentTemplate(
                R.id.rows,
                PendingIntent.getBroadcast(
                    context, 0, tick, PendingIntent.FLAG_UPDATE_CURRENT or open,
                ),
            )
        }
    }

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        super.onUpdate(context, manager, ids)
        manager.notifyAppWidgetViewDataChanged(ids, R.id.rows)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action != TICK) return
        val task = intent.getLongExtra(TASK, 0)
        if (task > 0) {
            Core.ask(context, "tick", "id" to task)
            Widget.updateAll(context)
        }
    }

    companion object {
        const val TICK = "app.calma.todo.TICK"
        const val TASK = "task"
    }
}

fun JSONObject.color(name: String) = getLong(name).toInt()

private fun card(look: JSONObject) =
    if (look.getBoolean("light")) R.drawable.card_light else R.drawable.card_dark
