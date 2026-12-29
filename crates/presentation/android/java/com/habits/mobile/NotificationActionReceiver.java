package com.habits.mobile;

import android.app.AlarmManager;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;

import org.json.JSONObject;

/** Handles notification buttons without opening the UI. */
public class NotificationActionReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null) return;
        Context ctx = context.getApplicationContext();
        String mode = intent.getStringExtra("mode");
        String habitId = intent.getStringExtra("habitId");
        String date = intent.getStringExtra("date");
        int code = intent.getIntExtra("code", 0);
        if (mode == null) return;
        NotificationManager manager = ctx.getSystemService(NotificationManager.class);
        if (manager != null) manager.cancel(code);

        if ("snooze".equals(mode)) {
            try {
                Intent again = new Intent(ctx, ReminderReceiver.class);
                again.setAction("com.habits.mobile.action.REMINDER");
                again.putExtra("code", code);
                again.putExtra("title", intent.getStringExtra("title"));
                again.putExtra("body", intent.getStringExtra("body"));
                again.putExtra("habitId", habitId);
                again.putExtra("date", date);
                again.putExtra("actions", true);
                again.putExtra("channel", HabitsBridge.CHANNEL_REMINDERS);
                PendingIntent pi = PendingIntent.getBroadcast(ctx, code, again,
                        PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
                AlarmManager alarms = ctx.getSystemService(AlarmManager.class);
                if (alarms != null) {
                    long at = System.currentTimeMillis() + 30L * 60L * 1000L;
                    try {
                        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S
                                || alarms.canScheduleExactAlarms()) {
                            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                        } else {
                            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                        }
                    } catch (SecurityException denied) {
                        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                    }
                }
            } catch (Throwable ignored) {}
            return;
        }

        boolean updated = false;
        if (habitId != null && !habitId.isEmpty()) {
            updated = HabitsDb.apply(ctx, habitId, date, mode);
        }
        try {
            JSONObject event = new JSONObject();
            event.put("action", mode);
            event.put("habitId", habitId == null ? "" : habitId);
            event.put("date", date == null ? "" : date);
            event.put("updated", updated);
            HabitsBridge.appendPendingAction(ctx, event.toString());
        } catch (Throwable ignored) {}
        HabitsBridge.updateWidgets();
    }
}
