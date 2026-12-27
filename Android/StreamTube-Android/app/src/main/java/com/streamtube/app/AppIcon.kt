package com.streamtube.app

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
import android.content.pm.PackageManager.DONT_KILL_APP

/**
 * The launcher icon and the logo in the app follow the accent colour, as on desktop. Each icon is an
 * activity-alias in the manifest. The gradients match the ic_launcher_background_* drawables.
 */
enum class AppIcon(val accent: Long, private val alias: String, val gradient: List<Long>) {
    /** The original logo: also the icon until an accent is picked. */
    Pink(0xFFF0307E, "MainActivity", listOf(0xFFFF5A5F, 0xFFF0307E, 0xFF7A3CF5)),
    Red(0xFFFF0033, "IconRed", listOf(0xFFFF2E82, 0xFFFF0033, 0xFFB33F05)),
    Purple(0xFFAB47BC, "IconPurple", listOf(0xFFA869C8, 0xFFAB47BC, 0xFF873466)),
    Blue(0xFF3EA6FF, "IconBlue", listOf(0xFF77DCFF, 0xFF3EA6FF, 0xFF0607DF)),
    Teal(0xFF00BFA5, "IconTeal", listOf(0xFF00E196, 0xFF00BFA5, 0xFF035286)),
    Green(0xFF2BA640, "IconGreen", listOf(0xFF37C433, 0xFF2BA640, 0xFF21755C)),
    Amber(0xFFFFA000, "IconAmber", listOf(0xFFFF872E, 0xFFFFA000, 0xFF97B305));

    private fun component(context: Context) = ComponentName(context.packageName, "com.streamtube.app.$alias")

    private fun isOn(context: Context) = when (context.packageManager.getComponentEnabledSetting(component(context))) {
        COMPONENT_ENABLED_STATE_DEFAULT -> this == Pink
        COMPONENT_ENABLED_STATE_ENABLED -> true
        else -> false
    }

    companion object {
        /** The icon for [accent]: its own, or the closest one for a colour without an icon. */
        fun of(accent: Long?): AppIcon {
            if (accent == null) return Pink
            fun distance(other: Long) = listOf(16, 8, 0).sumOf { s ->
                val d = ((accent shr s) and 255) - ((other shr s) and 255)
                d * d
            }
            return entries.minBy { distance(it.accent) }
        }

        /** Shows the icon for [accent] in the launcher. The new one goes on first, so there is always one. */
        fun apply(context: Context, accent: Long?) {
            val wanted = of(accent)
            fun set(icon: AppIcon, state: Int) = runCatching {
                context.packageManager.setComponentEnabledSetting(icon.component(context), state, DONT_KILL_APP)
            }.isSuccess
            if (!wanted.isOn(context) && !set(wanted, COMPONENT_ENABLED_STATE_ENABLED)) return
            entries.filter { it != wanted && it.isOn(context) }.forEach { set(it, COMPONENT_ENABLED_STATE_DISABLED) }
        }
    }
}
