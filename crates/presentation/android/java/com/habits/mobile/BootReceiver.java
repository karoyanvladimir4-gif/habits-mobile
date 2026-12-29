package com.habits.mobile;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Restores alarms and widgets after reboot, time changes or app update. */
public class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null) return;
        Context ctx = context.getApplicationContext();
        HabitsBridge.rescheduleFromPrefs(ctx);
        HabitsBridge.updateWidgets();
    }
}
