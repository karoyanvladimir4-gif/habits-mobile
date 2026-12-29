package com.habits.mobile;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import org.json.JSONObject;

/** One-tap toggle from the home-screen widget. */
public class WidgetActionReceiver extends BroadcastReceiver {
    public static final String ACTION_TOGGLE = "com.habits.mobile.action.WIDGET_TOGGLE";

    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || !ACTION_TOGGLE.equals(intent.getAction())) return;
        Context ctx = context.getApplicationContext();
        String habitId = intent.getStringExtra("habitId");
        String date = intent.getStringExtra("date");
        if (habitId == null || habitId.isEmpty()) return;
        boolean updated = HabitsDb.apply(ctx, habitId, date, "toggle");
        try {
            JSONObject event = new JSONObject();
            event.put("action", "toggle");
            event.put("habitId", habitId);
            event.put("date", date == null ? "" : date);
            event.put("updated", updated);
            HabitsBridge.appendPendingAction(ctx, event.toString());
        } catch (Throwable ignored) {}
        // Keep widget state in sync: if the app process is alive it will also
        // republish fresh rows on next refresh.
        WidgetProvider.updateAll(ctx);
        SmallWidgetProvider.updateAll(ctx);
    }
}
