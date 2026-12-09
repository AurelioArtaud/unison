package fr.lulu.unison.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.R
import fr.lulu.unison.playback.SleepTimer
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Type
import kotlinx.coroutines.delay

/** « 28 min », « 40 s » ou « Fin du titre » pendant que le minuteur tourne ; null sans minuteur. Se met à jour chaque seconde. */
@Composable
fun rememberSleepLabel(vm: AppViewModel): String? {
    val state by vm.sleepTimer.collectAsStateWithLifecycle()
    val armed = state
    return produceState<String?>(null, armed) {
        if (armed == null) { value = null; return@produceState }
        while (true) {
            val left = vm.sleepTimerRemainingMs()
            value = when {
                left == null -> "Fin du titre"
                left >= 3_600_000 -> {
                    val minutes = (left + 59_999) / 60_000
                    if (minutes % 60 == 0L) "${minutes / 60} h" else "${minutes / 60} h ${"%02d".format(minutes % 60)}"
                }
                left >= 60_000 -> "${(left + 59_999) / 60_000} min"
                else -> "${(left + 999) / 1_000} s"
            }
            delay(1_000)
        }
    }.value
}

/** Choix du minuteur de sommeil : une durée, la fin du titre en cours, ou désactiver celui qui tourne. */
@Composable
fun SleepTimerSheet(vm: AppViewModel, onDismiss: () -> Unit) {
    val label = rememberSleepLabel(vm)
    var custom by remember { mutableStateOf(false) }
    if (custom) {
        TextPrompt(
            "Durée du minuteur", "Minutes (1 à ${SleepTimer.MAX_MIN})", confirm = "Lancer", numeric = true,
            onDismiss = { custom = false },
        ) { text ->
            val minutes = text.toIntOrNull()?.takeIf { it >= 1 }
            if (minutes != null) { vm.startSleepTimer(minutes.coerceAtMost(SleepTimer.MAX_MIN)); onDismiss() }
        }
    }
    Sheet(onDismiss) {
        Text("Minuteur de sommeil", style = Type.Heading, color = Ink.Primary, modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp))
        Text(
            if (label == null) "La musique baisse doucement, puis s'arrête." else "Arrêt dans : $label",
            style = Type.Body, color = Ink.Secondary, modifier = Modifier.padding(horizontal = 22.dp).padding(bottom = 8.dp),
        )
        Column {
            SleepTimer.PRESETS_MIN.forEach { min ->
                SheetAction(R.drawable.ic_time_line, if (min == 60) "1 heure" else "$min minutes") { vm.startSleepTimer(min); onDismiss() }
            }
            SheetAction(R.drawable.ic_edit_line, "Durée personnalisée…") { custom = true }
            SheetAction(R.drawable.ic_music_line, "À la fin du titre") { vm.sleepAtTrackEnd(); onDismiss() }
            if (label != null) SheetAction(R.drawable.ic_close_line, "Désactiver le minuteur", tint = Ink.Danger) { vm.cancelSleepTimer(); onDismiss() }
        }
    }
}
