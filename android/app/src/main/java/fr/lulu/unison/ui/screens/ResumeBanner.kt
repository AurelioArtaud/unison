package fr.lulu.unison.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fr.lulu.unison.R
import fr.lulu.unison.account.Remote
import fr.lulu.unison.ui.AppViewModel
import fr.lulu.unison.ui.components.GlassButton
import fr.lulu.unison.ui.components.GlassPanel
import fr.lulu.unison.ui.components.PrimaryButton
import fr.lulu.unison.ui.theme.Ink
import fr.lulu.unison.ui.theme.Type

/**
 * Sur l'accueil : piloter un autre appareil du compte s'il est ouvert, sinon reprendre ici ce qu'il écoutait. Rien
 * s'il n'y a ni l'un ni l'autre.
 */
@Composable
fun ResumeBanner(vm: AppViewModel, modifier: Modifier = Modifier) {
    val offer by vm.resumeOffer.collectAsStateWithLifecycle()
    val remote by vm.remoteDevice.collectAsStateWithLifecycle()
    remote?.let { return RemotePanel(vm, it, modifier) }
    val o = offer ?: return
    GlassPanel(modifier.fillMaxWidth(), padding = PaddingValues(16.dp)) {
        Column {
            val seconds = o.positionMs / 1000
            Text(
                "${if (o.live) "En cours" else "Écouté"} sur ton ${o.deviceName} · %d:%02d".format(seconds / 60, seconds % 60),
                style = Type.Caption, color = Ink.Tertiary,
            )
            Text(o.track.title, style = Type.Row, color = Ink.Primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(o.track.artist, style = Type.Caption, color = Ink.Secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PrimaryButton("Reprendre ici", { vm.resumeHere() })
                GlassButton("Ignorer", { vm.dismissResume(o.track.id) })
            }
        }
    }
}

@Composable
private fun RemotePanel(vm: AppViewModel, device: Remote.Device, modifier: Modifier) {
    val track = device.track ?: return
    val duration = track.durationMs.coerceAtLeast(1)
    // La valeur sous le doigt pendant qu'on déplace le curseur.
    var scrub by remember(track.id) { mutableStateOf<Float?>(null) }
    GlassPanel(modifier.fillMaxWidth(), padding = PaddingValues(16.dp)) {
        Column {
            Text("${if (device.playing) "En cours" else "En pause"} sur ton ${device.name}", style = Type.Caption, color = Ink.Tertiary)
            Text(track.title, style = Type.Row, color = Ink.Primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(track.artist, style = Type.Caption, color = Ink.Secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Slider(
                value = scrub ?: device.positionMs.toFloat().coerceIn(0f, duration.toFloat()),
                onValueChange = { scrub = it },
                onValueChangeFinished = {
                    scrub?.let { vm.remoteSend(device.id, Remote.Action.Seek(it.toLong())) }
                    scrub = null
                },
                valueRange = 0f..duration.toFloat(),
                colors = SliderDefaults.colors(thumbColor = Ink.Primary, activeTrackColor = Ink.Primary, inactiveTrackColor = Ink.FillHover),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GlassButton(null, { vm.remoteSend(device.id, Remote.Action.Previous) }, icon = R.drawable.ic_prev_fill)
                GlassButton(
                    null,
                    { vm.remoteSend(device.id, if (device.playing) Remote.Action.Pause else Remote.Action.Play) },
                    icon = if (device.playing) R.drawable.ic_pause_fill else R.drawable.ic_play_fill,
                )
                GlassButton(null, { vm.remoteSend(device.id, Remote.Action.Next) }, icon = R.drawable.ic_next_fill)
                Spacer(Modifier.weight(1f))
                // A file on the other device's storage cannot be played here; it can still be controlled.
                if (device.track?.id?.let(fr.lulu.unison.library.LocalTrackId::isLocal) != true) {
                    PrimaryButton("Écouter ici", { vm.listenHere(device) })
                }
            }
        }
    }
}
