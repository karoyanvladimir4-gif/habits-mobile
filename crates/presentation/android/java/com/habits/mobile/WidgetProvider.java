package com.habits.mobile;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.widget.RemoteViews;

import org.json.JSONArray;
import org.json.JSONObject;

/** Home-screen widget with today's habits and one-tap marks. */
public class WidgetProvider extends AppWidgetProvider {
    public static void updateAll(Context context) {
        Context ctx = context.getApplicationContext();
        AppWidgetManager manager = AppWidgetManager.getInstance(ctx);
        ComponentName component = new ComponentName(ctx, WidgetProvider.class);
        int[] ids = manager.getAppWidgetIds(component);
        for (int id : ids) {
            updateWidget(ctx, manager, id);
        }
    }

    static void updateWidget(Context ctx, AppWidgetManager manager, int widgetId) {
        RemoteViews views = new RemoteViews(ctx.getPackageName(), R.layout.widget_habits);
        String json = HabitsBridge.prefs(ctx).getString("widget_json", "[]");
        String date = HabitsBridge.prefs(ctx).getString("widget_date", "");
        if (date == null || date.isEmpty()) date = HabitsDb.today(ctx);
        views.removeAllViews(R.id.widget_rows);
        int shown = 0;
        try {
            JSONArray rows = new JSONArray(json);
            for (int i = 0; i < rows.length() && shown < 6; i++) {
                JSONObject row = rows.optJSONObject(i);
                if (row == null) continue;
                boolean done = row.optBoolean("done", false);
                String name = row.optString("name", "");
                String id = row.optString("id", "");
                RemoteViews item = new RemoteViews(ctx.getPackageName(), R.layout.widget_row);
                item.setTextViewText(R.id.widget_row_text, (done ? "✓ " : "○ ") + name);
                Intent toggle = new Intent(ctx, WidgetActionReceiver.class);
                toggle.setAction(WidgetActionReceiver.ACTION_TOGGLE);
                toggle.putExtra("habitId", id);
                toggle.putExtra("date", date);
                toggle.putExtra("widgetId", widgetId);
                PendingIntent click = PendingIntent.getBroadcast(
                        ctx, widgetId * 100 + i, toggle,
                        PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
                item.setOnClickPendingIntent(R.id.widget_row_root, click);
                views.addView(R.id.widget_rows, item);
                shown++;
            }
        } catch (Throwable ignored) {}
        views.setViewVisibility(R.id.widget_empty, shown == 0 ? View.VISIBLE : View.GONE);
        Intent launch = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            PendingIntent open = PendingIntent.getActivity(ctx, widgetId, launch,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
            views.setOnClickPendingIntent(R.id.widget_title, open);
        }
        manager.updateAppWidget(widgetId, views);
    }

    @Override
    public void onUpdate(Context context, AppWidgetManager appWidgetManager, int[] appWidgetIds) {
        for (int id : appWidgetIds) {
            updateWidget(context.getApplicationContext(), appWidgetManager, id);
        }
    }
}
